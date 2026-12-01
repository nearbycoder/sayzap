//! The dictation controller. One thread owns the hold-to-talk state, the microphone, the engine
//! sidecar, cleanup, insertion, history and licensing; the window and HUD just render what it
//! pushes. Everything slow happens here or on helper threads, never on the UI thread.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Utc;
use crossbeam_channel::{Receiver, Sender, select, tick};
use rune::{AppHandle, LiveText, OverlayHandle};
use sayzap_core::cleanup::{self, TidyOptions};
use sayzap_core::engine::{EngineClient, EngineWriter};
use sayzap_core::history::{self, History};
use sayzap_core::hotkey::{Action, HoldMachine, Input, Toggle};
use sayzap_core::licensing::{Allowance, Entitlement, Licensing};
use sayzap_core::models::{self, Machine, Recommendation};
use sayzap_core::paths::Paths;
use sayzap_core::prompts;
use sayzap_core::settings::{GpuMode, Settings};
use sayzap_core::styles::{self, AppInfo, Style};
use sayzap_platform::audio::Capture;
use sayzap_platform::keys::{HotkeySpec, KeyInput, now_ms};
use sayzap_platform::sound::{self, Cue};
use sayzap_platform::{InsertError, Inserted};
use sayzap_proto::{ChatFormat, Device, Event, ModelKind, Request};

use crate::hud::{Hud, Phase, Waveform};
use crate::state::{Cmd, DownloadView, EngineStatus, LastResult, LicenseView, MicState, Snapshot, Ui, UpdateView};
use crate::tray::TraySlot;

pub enum Msg {
    Cmd(Cmd),
    Key(KeyInput),
    Engine(Event),
    DownloadProgress(String, u64, u64),
    DownloadDone(String, Result<(), String>),
    Inserted { id: u64, result: Result<Inserted, InsertError>, text: String },
    MicError(String),
    MicPermission(MicState),
    Update(Result<sayzap_core::updates::Check, String>),
    UpdateDownloaded(Result<std::path::PathBuf, String>),
}

struct Active {
    id: u64,
    started: Instant,
    locked: bool,
    app: Option<AppInfo>,
    style: Style,
    limit: Option<u64>,
}

struct Finishing {
    id: u64,
    app: Option<AppInfo>,
    style: Style,
    audio_ms: u64,
    released: Instant,
    language: Option<String>,
}

struct PendingRewrite {
    id: u64,
    raw: String,
    tidied: String,
    language: Option<String>,
    deadline: Instant,
}

pub struct Ports {
    pub ui: Option<AppHandle<Ui>>,
    pub hud: Option<OverlayHandle<Hud>>,
    pub tray: Option<TraySlot>,
}

pub struct Controller {
    paths: Paths,
    settings: Settings,
    ports: Ports,
    tx: Sender<Msg>,
    engine: Option<EngineClient>,
    writer: Option<EngineWriter>,
    estat: EngineStatus,
    devices: Vec<Device>,
    machine: Machine,
    rec: Option<Recommendation>,
    capture: Option<Capture>,
    capture_since: Option<Instant>,
    stream_to: Arc<AtomicU64>,
    prebuffer: Arc<Mutex<Vec<f32>>>,
    hold: HoldMachine,
    toggle: Toggle,
    watch: Option<sayzap_platform::keys::WatchHandle>,
    key_tx: Sender<KeyInput>,
    session: Option<Active>,
    finishing: Option<Finishing>,
    rewrite: Option<PendingRewrite>,
    next_id: u64,
    licensing: Licensing,
    history: History,
    downloads: HashMap<String, (Arc<AtomicBool>, DownloadView)>,
    installed: Vec<String>,
    wave: Arc<Waveform>,
    elapsed: LiveText,
    hud_hide_at: Option<Instant>,
    last: Option<LastResult>,
    hotkey_error: Option<String>,
    accessibility: bool,
    mic: MicState,
    engine_starts: VecDeque<Instant>,
    engine_restart_at: Option<Instant>,
    force_cpu: bool,
    last_perm_check: Instant,
    update: Option<UpdateView>,
    update_status: Option<String>,
    update_manifest: Option<sayzap_core::updates::Manifest>,
    last_update_check: Option<Instant>,
    bench: Option<String>,
    mic_devices: Vec<String>,
    resources: std::path::PathBuf,
    /// (raw transcript, style) for the dictation being inserted, for its history entry.
    pending_history: Option<(String, Style)>,
}

/// Where bundled resources (the VAD model, notices) live next to the executable.
pub fn resources_dir() -> std::path::PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    for cand in [dir.join("../Resources"), dir.join("resources"), dir.join("../share/sayzap"), dir.join("../../crates/sayzap/resources"), dir.join("../../../crates/sayzap/resources")] {
        if cand.exists() {
            return cand;
        }
    }
    std::path::PathBuf::from("crates/sayzap/resources")
}

impl Controller {
    pub fn spawn(paths: Paths, settings: Settings, ports: Ports, wave: Arc<Waveform>, elapsed: LiveText, cmd_rx: Receiver<Cmd>) -> std::thread::JoinHandle<()> {
        std::thread::Builder::new()
            .name("controller".into())
            .spawn(move || {
                let (tx, rx) = crossbeam_channel::unbounded::<Msg>();
                let (key_tx, key_rx) = crossbeam_channel::unbounded::<KeyInput>();
                let now = Utc::now();
                let licensing = Licensing::load(&paths.license_file(), &paths.usage_file(), sayzap_core::licensing::embedded_public_key(), now);
                let mut history = History::load(&paths.history_file());
                if let Some(days) = settings.history_retention_days {
                    let _ = history.prune(days, now);
                }
                let machine = Machine {
                    ram_mb: sayzap_platform::sysinfo::total_ram_mb(),
                    cpu_threads: sayzap_platform::sysinfo::cpu_threads(),
                    gpu_backend: None,
                    gpu_name: None,
                    gpu_memory_mb: 0,
                    unified_memory: cfg!(all(target_os = "macos", target_arch = "aarch64")),
                };
                let mut c = Controller {
                    paths,
                    settings,
                    ports,
                    tx: tx.clone(),
                    engine: None,
                    writer: None,
                    estat: EngineStatus::default(),
                    devices: Vec::new(),
                    machine,
                    rec: None,
                    capture: None,
                    capture_since: None,
                    stream_to: Arc::new(AtomicU64::new(0)),
                    prebuffer: Arc::new(Mutex::new(Vec::new())),
                    hold: HoldMachine::for_modifier(true),
                    toggle: Toggle::default(),
                    watch: None,
                    key_tx,
                    session: None,
                    finishing: None,
                    rewrite: None,
                    next_id: 1,
                    licensing,
                    history,
                    downloads: HashMap::new(),
                    installed: Vec::new(),
                    wave,
                    elapsed,
                    hud_hide_at: None,
                    last: None,
                    hotkey_error: None,
                    accessibility: sayzap_platform::permissions().accessibility,
                    mic: MicState::Unknown,
                    engine_starts: VecDeque::new(),
                    engine_restart_at: None,
                    force_cpu: false,
                    last_perm_check: Instant::now(),
                    update: None,
                    update_status: None,
                    update_manifest: None,
                    last_update_check: None,
                    bench: None,
                    mic_devices: Vec::new(),
                    resources: resources_dir(),
                    pending_history: None,
                };
                c.run(rx, cmd_rx, key_rx);
            })
            .expect("spawn controller")
    }

    fn run(&mut self, rx: Receiver<Msg>, cmd_rx: Receiver<Cmd>, key_rx: Receiver<KeyInput>) {
        self.refresh_installed();
        self.install_bundled_vad();
        self.mic = mic_state();
        self.mic_devices = sayzap_platform::audio::input_devices();
        self.restart_watcher();
        self.start_engine();
        if self.settings.launch_at_login && installed_build() {
            let _ = sayzap_platform::set_launch_at_login(true);
        }
        self.push();
        self.push_history();
        let ticker = tick(Duration::from_millis(30));
        loop {
            select! {
                recv(cmd_rx) -> m => match m {
                    Ok(Cmd::Quit) | Err(_) => break,
                    Ok(cmd) => self.on_cmd(cmd),
                },
                recv(key_rx) -> m => if let Ok(k) = m { self.on_key(k) },
                recv(rx) -> m => if let Ok(m) = m { self.on_msg(m) },
                recv(ticker) -> _ => self.on_tick(),
            }
        }
        self.capture = None;
        if let Some(mut e) = self.engine.take() {
            e.shutdown();
        }
    }

    // ------------------------------------------------------------------ snapshots

    fn license_view(&self) -> LicenseView {
        match self.licensing.entitlement(Utc::now()) {
            Entitlement::Licensed(l) => LicenseView::Licensed { email: l.email.clone(), short_id: l.short_id(), test: l.test },
            Entitlement::Trial { days_left, .. } => LicenseView::Trial { days_left },
            Entitlement::Free { seconds_left_today } => LicenseView::Free { seconds_left: seconds_left_today },
        }
    }

    fn snapshot(&self) -> Snapshot {
        let mut machine = self.machine.clone();
        if let Some(gpu) = self.devices.iter().find(|d| d.kind == "gpu" || d.kind == "igpu") {
            machine.gpu_backend = Some(gpu.backend.clone());
            machine.gpu_name = Some(gpu.description.clone());
            machine.gpu_memory_mb = gpu.memory_total_mb;
        }
        Snapshot {
            engine: self.estat.clone(),
            license: Some(self.license_view()),
            installed: self.installed.clone(),
            downloads: self.downloads.iter().map(|(k, (_, v))| (k.clone(), v.clone())).collect::<BTreeMap<_, _>>(),
            machine: Some(machine),
            recommendation: self.rec.clone(),
            stats: self.history.stats(Utc::now()),
            accessibility: self.accessibility,
            mic: self.mic,
            hotkey_error: self.hotkey_error.clone(),
            dictating: self.session.is_some(),
            last: self.last.clone(),
            update: self.update.clone(),
            update_status: self.update_status.clone(),
            mic_devices: self.mic_devices.clone(),
            bench: self.bench.clone(),
            test_build: sayzap_core::licensing::is_test_build(),
            session: format!("{:?}", sayzap_platform::session()),
        }
    }

    fn push(&self) {
        let snap = self.snapshot();
        if let Some(tray) = &self.ports.tray {
            crate::tray::refresh(tray, &snap, &self.settings);
        }
        if let Some(ui) = &self.ports.ui {
            ui.update(move |ui, _| ui.snap = snap);
        }
    }

    fn push_history(&self) {
        let list: Vec<_> = self.history.recent().take(500).cloned().collect();
        if let Some(ui) = &self.ports.ui {
            ui.update(move |ui, _| ui.history = list);
        }
    }

    fn hud(&mut self, f: impl FnOnce(&mut Hud) + Send + 'static, show: bool, hide_after: Option<Duration>) {
        self.hud_hide_at = hide_after.map(|d| Instant::now() + d);
        if let Some(h) = &self.ports.hud {
            h.update(move |hud, _| f(hud));
            if show {
                h.show();
            }
        }
    }

    fn hud_error(&mut self, message: &str) {
        let m = message.to_string();
        if self.settings.sounds {
            sound::play(Cue::Error);
        }
        self.hud(move |h| h.phase = Phase::Error(m), true, Some(Duration::from_millis(3200)));
    }

    // ------------------------------------------------------------------ commands

    fn on_cmd(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::ApplySettings(new) => self.apply_settings(*new),
            Cmd::ToggleDictation => match self.toggle.press() {
                Action::Start { locked } if self.session.is_none() => {
                    self.start_capture();
                    self.begin(locked);
                }
                _ => {
                    if self.session.is_some() {
                        self.end();
                    }
                    self.toggle.session_ended();
                }
            },
            Cmd::StopDictation => self.end(),
            Cmd::CancelDictation => self.cancel(),
            Cmd::Download(id) => self.download(&id),
            Cmd::CancelDownload(id) => {
                if let Some((cancel, _)) = self.downloads.remove(&id) {
                    cancel.store(true, Ordering::Relaxed);
                }
                self.push();
            }
            Cmd::DeleteModel(id) => self.delete_model(&id),
            Cmd::Activate(key) => {
                let result = self.licensing.activate(&key, Utc::now());
                let msg = match &result {
                    Ok(l) => (true, format!("Activated — thank you! Licensed to {}.", l.email)),
                    Err(e) => (false, e.to_string()),
                };
                log::info!("license activation: {}", if msg.0 { "ok" } else { "refused" });
                if let Some(ui) = &self.ports.ui {
                    let ok = msg.0;
                    ui.update(move |ui, _| {
                        ui.license_message = Some(msg);
                        if ok {
                            ui.license_edit.clear();
                            ui.transfer_key = None;
                        }
                    });
                }
                self.push();
            }
            Cmd::Deactivate => {
                let key = self.licensing.deactivate();
                if let Some(ui) = &self.ports.ui {
                    ui.update(move |ui, _| {
                        ui.transfer_key = key;
                        ui.license_message = None;
                    });
                }
                self.push();
            }
            Cmd::HistoryDelete(id) => {
                let _ = self.history.delete(id);
                self.push();
            }
            Cmd::HistoryClear => {
                let _ = self.history.clear();
                self.push();
                self.push_history();
            }
            Cmd::Copy(text) => {
                if let Err(e) = sayzap_platform::copy_to_clipboard(&text) {
                    log::warn!("copy failed: {e}");
                }
            }
            Cmd::Bench => {
                if let Some(e) = &self.engine {
                    self.bench = Some("Running…".into());
                    let _ = e.send(&Request::Bench { id: 0, seconds: 8.0 });
                    self.push();
                }
            }
            Cmd::CheckUpdates => self.check_updates(true),
            Cmd::InstallUpdate => self.install_update(),
            Cmd::RequestAccessibility => {
                if !sayzap_platform::request_accessibility() {
                    sayzap_platform::open_privacy_settings(sayzap_platform::PrivacyPane::Accessibility);
                }
            }
            Cmd::RequestMicrophone => {
                if cfg!(target_os = "macos") {
                    let tx = self.tx.clone();
                    rune::Recorder::request_permission(move |p| {
                        let _ = tx.send(Msg::MicPermission(match p {
                            rune::MicPermission::Granted => MicState::Granted,
                            rune::MicPermission::Denied | rune::MicPermission::Restricted => MicState::Denied,
                            _ => MicState::Unknown,
                        }));
                    });
                } else {
                    // Opening the stream is what asks on Windows/Linux.
                    match Capture::start(self.settings.mic_device.as_deref(), |_, _| {}) {
                        Ok(_) => self.mic = MicState::Granted,
                        Err(_) => self.mic = MicState::Denied,
                    }
                    self.push();
                }
            }
            Cmd::RefreshPermissions => self.check_permissions(true),
            Cmd::OpenPrivacy(which) => sayzap_platform::open_privacy_settings(if which == "microphone" { sayzap_platform::PrivacyPane::Microphone } else { sayzap_platform::PrivacyPane::Accessibility }),
            Cmd::OpenUrl(url) => open_url(&url),
            Cmd::RevealLogs => open_path(&self.paths.logs),
            Cmd::Quit => {}
        }
    }

    fn apply_settings(&mut self, new: Settings) {
        let old = std::mem::replace(&mut self.settings, new);
        if let Err(e) = self.settings.save(&self.paths.settings_file()) {
            log::error!("couldn't save settings: {e}");
        }
        if old.ptt_hotkey != self.settings.ptt_hotkey || old.double_tap_lock != self.settings.double_tap_lock {
            self.restart_watcher();
        }
        if old.launch_at_login != self.settings.launch_at_login && installed_build() {
            if let Err(e) = sayzap_platform::set_launch_at_login(self.settings.launch_at_login) {
                log::warn!("launch at login: {e}");
            }
        }
        if old.gpu != self.settings.gpu {
            self.estat.stt = None;
            self.estat.llm = None;
        }
        if old.stt_model != self.settings.stt_model || old.llm_model != self.settings.llm_model || old.ai_cleanup != self.settings.ai_cleanup || old.gpu != self.settings.gpu {
            if !self.settings.ai_cleanup && self.estat.llm.is_some() {
                if let Some(e) = &self.engine {
                    let _ = e.send(&Request::Unload { model: ModelKind::Llm });
                }
                self.estat.llm = None;
            }
            self.load_models();
        }
        if old.hud_position != self.settings.hud_position {
            if let Some(h) = &self.ports.hud {
                h.place(hud_edge(&self.settings), 72.0);
            }
        }
        if old.history_retention_days != self.settings.history_retention_days {
            if let Some(d) = self.settings.history_retention_days {
                let _ = self.history.prune(d, Utc::now());
                self.push_history();
            }
        }
        self.push();
    }

    // ------------------------------------------------------------------ keys and sessions

    fn restart_watcher(&mut self) {
        self.watch = None;
        self.hotkey_error = None;
        let spec_text = self.settings.ptt_hotkey.trim().to_string();
        if spec_text.is_empty() {
            return;
        }
        let spec = match HotkeySpec::parse(&spec_text) {
            Ok(s) => s,
            Err(e) => {
                self.hotkey_error = Some(e.to_string());
                return;
            }
        };
        self.hold = if spec.is_modifier() { HoldMachine::for_modifier(self.settings.double_tap_lock) } else { HoldMachine::for_chord(self.settings.double_tap_lock) };
        match sayzap_platform::watch_hotkey(&spec, self.key_tx.clone()) {
            Ok(h) => self.watch = Some(h),
            Err(e) => {
                log::warn!("hold-to-talk watcher: {e}");
                self.hotkey_error = Some(e.to_string());
            }
        }
    }

    fn on_key(&mut self, k: KeyInput) {
        let (input, escape) = match k {
            KeyInput::Down(t) => (Input::Down(t), false),
            KeyInput::Up(t) => (Input::Up(t), false),
            KeyInput::Other(t) => (Input::Other(t), false),
            KeyInput::Escape(t) => (Input::Other(t), true),
        };
        if escape && (self.session.is_some() || self.finishing.is_some()) {
            self.cancel();
            self.hold.session_ended();
            return;
        }
        // Pre-roll: open the microphone the moment the key goes down so the first syllable
        // isn't lost while we wait to see whether it's a hold or a tap.
        if matches!(k, KeyInput::Down(_)) && self.session.is_none() && self.capture.is_none() {
            self.start_capture();
        }
        if let Some(action) = self.hold.feed(input) {
            self.on_action(action);
        }
        if self.session.is_none() && !self.hold.is_active() && matches!(k, KeyInput::Up(_) | KeyInput::Other(_)) {
            // It was a tap or a shortcut: close the pre-roll after a moment (a double-tap may follow).
        }
    }

    fn on_action(&mut self, action: Action) {
        match action {
            Action::Start { locked } => self.begin(locked),
            Action::Stop => self.end(),
            Action::Cancel => self.cancel(),
        }
    }

    fn start_capture(&mut self) {
        if self.capture.is_some() {
            return;
        }
        self.prebuffer.lock().unwrap_or_else(|e| e.into_inner()).clear();
        let stream_to = Arc::clone(&self.stream_to);
        let prebuffer = Arc::clone(&self.prebuffer);
        let writer = self.writer.clone();
        let wave = Arc::clone(&self.wave);
        match Capture::start(self.settings.mic_device.as_deref(), move |samples, level| {
            wave.push(level);
            let id = stream_to.load(Ordering::Acquire);
            if id == 0 {
                let mut pb = prebuffer.lock().unwrap_or_else(|e| e.into_inner());
                pb.extend_from_slice(samples);
                // Keep at most ~1.5 s of pre-roll.
                if pb.len() > 24_000 {
                    let drop = pb.len() - 24_000;
                    pb.drain(..drop);
                }
            } else if let Some(w) = &writer {
                let _ = w.audio(id, samples);
            }
        }) {
            Ok(c) => {
                self.capture = Some(c);
                self.capture_since = Some(Instant::now());
                if self.mic != MicState::Granted {
                    self.mic = MicState::Granted;
                }
            }
            Err(e) => {
                log::warn!("microphone: {e}");
                let _ = self.tx.send(Msg::MicError(e));
            }
        }
    }

    fn stop_capture(&mut self) {
        // Dropping flushes the last partial chunk to whatever `stream_to` says.
        self.capture = None;
        self.capture_since = None;
        self.stream_to.store(0, Ordering::Release);
        self.wave.reset();
    }

    fn begin(&mut self, locked: bool) {
        if self.session.is_some() || self.finishing.is_some() {
            return;
        }
        let limit = match self.licensing.allowance(Utc::now()) {
            Allowance::UsedUp => {
                self.stop_capture();
                self.hold.session_ended();
                self.toggle.session_ended();
                self.hud_error("Today's 5 free minutes are used up. Buy Sayzap to keep talking.");
                return;
            }
            Allowance::Seconds(s) => Some(s),
            Allowance::Unlimited => None,
        };
        let not_ready = if self.writer.is_none() || !self.estat.ready {
            Some("The speech engine is starting. Try again in a moment.".to_string())
        } else if self.estat.stt.is_none() {
            Some(match self.downloads.get(&self.settings.stt_model) {
                Some((_, d)) if d.total > 0 => format!("Still downloading the speech model ({}%).", d.done * 100 / d.total),
                _ if !self.estat.loading.is_empty() => "Loading the speech model…".to_string(),
                _ => "No speech model yet — open Sayzap › Models.".to_string(),
            })
        } else {
            None
        };
        if let Some(msg) = not_ready {
            self.stop_capture();
            self.hold.session_ended();
            self.toggle.session_ended();
            self.hud_error(&msg);
            return;
        }
        if self.capture.is_none() {
            self.start_capture();
            if self.capture.is_none() {
                self.hold.session_ended();
                self.toggle.session_ended();
                return;
            }
        }
        let app = sayzap_platform::focused_app().filter(|a| a.pid != Some(std::process::id()) || true);
        let (style, _) = styles::style_for(app.as_ref(), &self.settings.app_rules, self.settings.default_style);
        let id = self.next_id;
        self.next_id += 1;
        let language = (self.settings.language != "auto").then(|| self.settings.language.clone());
        if let Some(w) = &self.writer {
            let _ = w.send(&Request::SessionStart { id, language, prompt: self.settings.whisper_prompt(), partials: self.settings.live_preview, accuracy: self.settings.accuracy });
            let pre: Vec<f32> = std::mem::take(&mut *self.prebuffer.lock().unwrap_or_else(|e| e.into_inner()));
            if !pre.is_empty() {
                let _ = w.audio(id, &pre);
            }
        }
        self.stream_to.store(id, Ordering::Release);
        self.session = Some(Active { id, started: Instant::now(), locked, app, style, limit });
        if self.settings.sounds {
            sound::play(Cue::Start);
        }
        let label = style.label().to_string();
        let show_style = style != Style::Clean;
        self.elapsed.set("0:00");
        self.hud(
            move |h| {
                h.phase = Phase::Listening;
                h.partial.clear();
                h.locked = locked;
                h.limit_left = None;
                h.style = show_style.then_some(label);
            },
            true,
            None,
        );
        self.push();
    }

    fn end(&mut self) {
        let Some(s) = self.session.take() else { return };
        let audio_ms = s.started.elapsed().as_millis() as u64;
        self.stop_capture();
        if let Some(w) = &self.writer {
            let _ = w.send(&Request::SessionEnd { id: s.id });
        }
        self.toggle.session_ended();
        self.finishing = Some(Finishing { id: s.id, app: s.app, style: s.style, audio_ms, released: Instant::now(), language: None });
        if self.settings.sounds {
            sound::play(Cue::Stop);
        }
        self.hud(|h| h.phase = Phase::Working("Zapping…".into()), true, None);
        self.push();
    }

    fn cancel(&mut self) {
        if let Some(s) = self.session.take() {
            if let Some(w) = &self.writer {
                let _ = w.send(&Request::SessionCancel { id: s.id });
            }
        }
        self.finishing = None;
        self.rewrite = None;
        self.stop_capture();
        self.toggle.session_ended();
        self.hud(|h| h.phase = Phase::Hidden, false, Some(Duration::ZERO));
        self.push();
    }

    // ------------------------------------------------------------------ engine

    fn start_engine(&mut self) {
        self.engine_restart_at = None;
        let Some(exe) = sayzap_core::engine::locate() else {
            self.estat.error = Some("Sayzap's speech engine is missing. Reinstall Sayzap.".into());
            return;
        };
        self.engine_starts.push_back(Instant::now());
        while self.engine_starts.len() > 5 {
            self.engine_starts.pop_front();
        }
        let log = self.paths.logs.join("engine.log");
        match EngineClient::spawn(&exe, Some(&log), || {}) {
            Ok(mut client) => {
                self.writer = Some(client.writer());
                self.estat = EngineStatus { running: true, ..Default::default() };
                // Forward the engine's events into our queue.
                let (_unused_tx, dummy) = std::sync::mpsc::channel();
                let events = std::mem::replace(&mut client.events, dummy);
                let tx = self.tx.clone();
                let _ = std::thread::Builder::new().name("engine-forward".into()).spawn(move || {
                    while let Ok(ev) = events.recv() {
                        if tx.send(Msg::Engine(ev)).is_err() {
                            break;
                        }
                    }
                });
                self.engine = Some(client);
            }
            Err(e) => {
                self.estat.error = Some(format!("Couldn't start the speech engine: {e}"));
            }
        }
    }

    fn on_engine(&mut self, ev: Event) {
        match ev {
            Event::Ready { devices, gpu_backend, .. } => {
                self.estat.ready = true;
                self.estat.error = None;
                self.devices = devices;
                let gpu = self.devices.iter().find(|d| d.kind == "gpu" || d.kind == "igpu").cloned();
                self.estat.gpu_backend = gpu_backend.map(|b| if b == "MTL" { "Metal".to_string() } else { b });
                self.estat.gpu_name = gpu.as_ref().map(|g| g.description.clone());
                let mut m = self.machine.clone();
                if let Some(g) = &gpu {
                    m.gpu_backend = self.estat.gpu_backend.clone();
                    m.gpu_name = Some(g.description.clone());
                    m.gpu_memory_mb = g.memory_total_mb;
                }
                if self.force_cpu || self.settings.gpu == GpuMode::Off {
                    m.gpu_backend = None;
                }
                let rec = models::recommend(&m);
                if self.settings.stt_model.is_empty() {
                    self.settings.stt_model = rec.stt.into();
                    self.settings.llm_model = rec.llm.unwrap_or("").into();
                    if rec.llm.is_none() {
                        self.settings.ai_cleanup = false;
                    }
                    let _ = self.settings.save(&self.paths.settings_file());
                    let s = self.settings.clone();
                    if let Some(ui) = &self.ports.ui {
                        ui.update(move |ui, _| ui.settings = s);
                    }
                }
                self.rec = Some(rec);
                self.load_vad();
                self.load_models();
            }
            Event::Loaded { model, info, gpu, ms } => {
                log::info!("loaded {model:?} in {ms} ms: {info} (gpu {gpu})");
                match model {
                    ModelKind::Stt => {
                        self.estat.stt = Some(self.settings.stt_model.clone());
                        self.estat.loading.retain(|m| *m != self.settings.stt_model);
                    }
                    ModelKind::Llm => {
                        self.estat.llm = Some(self.settings.llm_model.clone());
                        self.estat.loading.retain(|m| *m != self.settings.llm_model);
                    }
                    ModelKind::Vad => self.estat.vad = true,
                }
            }
            Event::Unloaded { model } => match model {
                ModelKind::Stt => self.estat.stt = None,
                ModelKind::Llm => self.estat.llm = None,
                ModelKind::Vad => self.estat.vad = false,
            },
            Event::Partial { id, text, .. } => {
                if self.session.as_ref().is_some_and(|s| s.id == id) {
                    let shown = cleanup::tidy(&text, &TidyOptions { spoken_commands: false, ..Default::default() });
                    let tail: String = {
                        let chars: Vec<char> = shown.chars().collect();
                        chars[chars.len().saturating_sub(90)..].iter().collect()
                    };
                    self.hud(move |h| h.partial = tail, false, None);
                }
            }
            Event::Final { id, text, language, speech, decode_ms, .. } => {
                let Some(f) = self.finishing.as_ref().filter(|f| f.id == id) else { return };
                log::info!("final in {decode_ms} ms after {} ms of audio ({} ms since release)", f.audio_ms, f.released.elapsed().as_millis());
                if !speech || text.trim().is_empty() {
                    self.finishing = None;
                    self.hud(|h| h.phase = Phase::Error("Didn't catch that — try again.".into()), true, Some(Duration::from_millis(1600)));
                    return;
                }
                let style = f.style;
                let tidied = if self.settings.tidy || !self.settings.replacements.is_empty() {
                    cleanup::tidy(&text, &TidyOptions {
                        remove_fillers: self.settings.tidy,
                        spoken_commands: self.settings.spoken_commands,
                        replacements: &self.settings.replacements,
                        language: language.as_deref(),
                        style,
                    })
                } else {
                    text.trim().to_string()
                };
                let use_llm = self.settings.ai_cleanup && style.uses_llm() && self.estat.llm.is_some() && cleanup::word_count(&tidied) >= 3;
                if use_llm {
                    let messages = prompts::build(style, &tidied, &self.settings.vocabulary, language.as_deref());
                    if let Some(w) = &self.writer {
                        let _ = w.send(&Request::Rewrite { id, messages, max_tokens: prompts::max_tokens(&tidied, style) });
                    }
                    self.rewrite = Some(PendingRewrite { id, raw: text, tidied, language, deadline: Instant::now() + Duration::from_secs(8) });
                    self.hud(|h| h.phase = Phase::Working("Polishing…".into()), false, None);
                } else {
                    self.deliver(id, tidied, text, language);
                }
            }
            Event::RewriteDone { id, text, ms, .. } => {
                let Some(r) = self.rewrite.take_if(|r| r.id == id) else { return };
                let style = self.finishing.as_ref().map(|f| f.style).unwrap_or_default();
                let accepted = prompts::accept(&r.tidied, &text, style);
                log::info!("rewrite in {ms} ms ({})", if accepted.is_some() { "accepted" } else { "rejected, using rules" });
                let mut out = accepted.unwrap_or_else(|| r.tidied.clone());
                // The model may have undone a replacement; apply them again.
                if !self.settings.replacements.is_empty() {
                    out = cleanup::tidy(&out, &TidyOptions { remove_fillers: false, spoken_commands: false, replacements: &self.settings.replacements, language: r.language.as_deref(), style });
                }
                self.deliver(id, out, r.raw, r.language);
            }
            Event::BenchDone { audio_ms, decode_ms, realtime_factor, .. } => {
                self.bench = Some(format!("{:.1} s of audio transcribed in {} ms ({:.0}× faster than real time)", audio_ms as f32 / 1000.0, decode_ms, 1.0 / realtime_factor.max(0.001)));
            }
            Event::Error { id, message, fatal } => {
                log::warn!("engine error (id {id:?}, fatal {fatal}): {message}");
                if fatal {
                    let was_loading_gpu = !self.estat.loading.is_empty() && !self.force_cpu && self.settings.gpu == GpuMode::Auto;
                    self.engine = None;
                    self.writer = None;
                    self.estat = EngineStatus { error: Some("The speech engine stopped; restarting…".into()), ..Default::default() };
                    if was_loading_gpu {
                        log::warn!("engine died while loading on the GPU; retrying on the CPU");
                        self.force_cpu = true;
                    }
                    let recent = self.engine_starts.iter().filter(|t| t.elapsed() < Duration::from_secs(60)).count();
                    self.engine_restart_at = Some(Instant::now() + Duration::from_millis(if recent >= 3 { 15_000 } else { 800 }));
                    if self.session.is_some() || self.finishing.is_some() {
                        self.session = None;
                        self.finishing = None;
                        self.stop_capture();
                        self.hud_error("The speech engine restarted — please try again.");
                    }
                } else if let Some(id) = id {
                    if self.finishing.as_ref().is_some_and(|f| f.id == id) {
                        if let Some(r) = self.rewrite.take_if(|r| r.id == id) {
                            self.deliver(id, r.tidied, r.raw, r.language);
                        } else {
                            self.finishing = None;
                            self.hud_error(&message);
                        }
                    }
                } else {
                    self.estat.error = Some(message);
                    self.estat.loading.clear();
                }
            }
            Event::Log { .. } => {}
        }
        self.push();
    }

    fn load_vad(&mut self) {
        let Some(spec) = models::get("silero-vad") else { return };
        if !models::is_installed(spec, &self.paths.models_dir()) {
            return;
        }
        if let Some(w) = &self.writer {
            let _ = w.send(&Request::LoadVad { path: models::path_of(spec, &self.paths.models_dir()).display().to_string() });
        }
    }

    fn load_models(&mut self) {
        let Some(w) = self.writer.clone() else { return };
        if !self.estat.ready {
            return;
        }
        let dir = self.paths.models_dir();
        let use_gpu = self.settings.gpu == GpuMode::Auto && !self.force_cpu;
        if let Some(spec) = models::get(&self.settings.stt_model) {
            if models::is_installed(spec, &dir) && self.estat.stt.as_deref() != Some(spec.id) && !self.estat.loading.iter().any(|m| m == spec.id) {
                self.estat.loading.push(spec.id.into());
                let _ = w.send(&Request::LoadStt { path: models::path_of(spec, &dir).display().to_string(), use_gpu, flash_attn: use_gpu });
            }
        }
        if self.settings.ai_cleanup {
            if let Some(spec) = models::get(&self.settings.llm_model) {
                if models::is_installed(spec, &dir) && self.estat.llm.as_deref() != Some(spec.id) && !self.estat.loading.iter().any(|m| m == spec.id) {
                    self.estat.loading.push(spec.id.into());
                    let _ = w.send(&Request::LoadLlm { path: models::path_of(spec, &dir).display().to_string(), use_gpu, n_ctx: 4096, format: ChatFormat::ChatmlNoThink });
                }
            }
        }
    }

    // ------------------------------------------------------------------ delivery

    fn deliver(&mut self, id: u64, text: String, raw: String, language: Option<String>) {
        let Some(f) = self.finishing.as_ref().filter(|f| f.id == id) else { return };
        let app = f.app.clone();
        let style = f.style;
        let out = cleanup::with_trailing_space(&text, self.settings.trailing_space);
        let method = self.settings.insert_method.clone();
        let restore = self.settings.restore_clipboard;
        let tx = self.tx.clone();
        if let Some(f) = self.finishing.as_mut() {
            f.language = language;
        }
        self.pending_history = Some((raw, style));
        std::thread::spawn(move || {
            let result = sayzap_platform::insert_text(&out, &method, restore, app.as_ref());
            let _ = tx.send(Msg::Inserted { id, result, text });
        });
    }
}

/// History details waiting for the insertion result.
impl Controller {
    fn on_inserted(&mut self, id: u64, result: Result<Inserted, InsertError>, text: String) {
        let Some(f) = self.finishing.take().filter(|f| f.id == id) else { return };
        let (raw, style) = self.pending_history.take().unwrap_or((text.clone(), f.style));
        let inserted = matches!(result, Ok(Inserted::Typed) | Ok(Inserted::Pasted));
        log::info!("insertion into {:?}: {:?} ({} ms after release)", f.app.as_ref().map(|a| a.id.as_str()), result, f.released.elapsed().as_millis());
        match &result {
            Ok(Inserted::Typed) | Ok(Inserted::Pasted) => {
                let words = cleanup::word_count(&text);
                self.hud(move |h| h.phase = Phase::Done(format!("{words} word{}", if words == 1 { "" } else { "s" })), true, Some(Duration::from_millis(900)));
            }
            Ok(Inserted::Clipboard) => {
                let k = if cfg!(target_os = "macos") { "⌘V" } else { "Ctrl+V" };
                self.hud(move |h| h.phase = Phase::Done(format!("Copied — press {k} to paste")), true, Some(Duration::from_millis(3000)));
            }
            Err(InsertError::NeedsAccessibility) => {
                self.accessibility = false;
                self.hud_error("Allow Accessibility so Sayzap can type — your text is on the clipboard.");
            }
            Err(e) => {
                let _ = sayzap_platform::copy_to_clipboard(&text);
                self.hud_error(&format!("{e} (copied to clipboard)"));
            }
        }
        let now = Utc::now();
        if self.settings.history_enabled {
            let entry = history::entry(&text, &raw, f.app.as_ref().map(|a| if a.name.is_empty() { a.id.clone() } else { a.name.clone() }), style, f.language.clone(), f.audio_ms, inserted, now);
            let _ = self.history.add(entry);
            self.push_history();
        }
        self.licensing.record(f.audio_ms, now);
        self.last = Some(LastResult { text, app: f.app.map(|a| a.name), style, inserted, ms: f.released.elapsed().as_millis() as u64 });
        self.push();
    }

    // ------------------------------------------------------------------ models

    fn refresh_installed(&mut self) {
        let dir = self.paths.models_dir();
        self.installed = models::CATALOG.iter().filter(|m| models::is_installed(m, &dir)).map(|m| m.id.to_string()).collect();
    }

    fn install_bundled_vad(&mut self) {
        let Some(spec) = models::get("silero-vad") else { return };
        let dir = self.paths.models_dir();
        if models::is_installed(spec, &dir) {
            return;
        }
        let bundled = self.resources.join(spec.file);
        if bundled.exists() {
            if let Err(e) = models::install_from_file(spec, &bundled, &dir) {
                log::warn!("bundled VAD model rejected: {e}");
            }
        } else {
            // Not bundled (development build): fetch it like any other model.
            self.download("silero-vad");
        }
        self.refresh_installed();
    }

    fn download(&mut self, id: &str) {
        let Some(spec) = models::get(id) else { return };
        if self.downloads.contains_key(id) || models::is_installed(spec, &self.paths.models_dir()) {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.downloads.insert(id.into(), (Arc::clone(&cancel), DownloadView { done: 0, total: spec.size, error: None }));
        let tx = self.tx.clone();
        let dir = self.paths.models_dir();
        let id = id.to_string();
        std::thread::Builder::new()
            .name(format!("download-{id}"))
            .spawn(move || {
                let mut last = Instant::now();
                let result = models::download(spec, &dir, &cancel, |done, total| {
                    if last.elapsed() > Duration::from_millis(150) || done == total {
                        last = Instant::now();
                        let _ = tx.send(Msg::DownloadProgress(id.clone(), done, total));
                    }
                });
                let _ = tx.send(Msg::DownloadDone(id.clone(), result.map(|_| ()).map_err(|e| e.to_string())));
            })
            .ok();
        self.push();
    }

    fn delete_model(&mut self, id: &str) {
        let Some(spec) = models::get(id) else { return };
        if let Some(w) = &self.writer {
            if self.estat.stt.as_deref() == Some(id) {
                let _ = w.send(&Request::Unload { model: ModelKind::Stt });
                self.estat.stt = None;
            }
            if self.estat.llm.as_deref() == Some(id) {
                let _ = w.send(&Request::Unload { model: ModelKind::Llm });
                self.estat.llm = None;
            }
        }
        // Give the engine a moment to close the file (Windows refuses to delete open files).
        std::thread::sleep(Duration::from_millis(150));
        if let Err(e) = models::remove(spec, &self.paths.models_dir()) {
            log::warn!("couldn't delete {id}: {e}");
        }
        self.refresh_installed();
        self.push();
    }

    // ------------------------------------------------------------------ updates

    fn check_updates(&mut self, manual: bool) {
        self.last_update_check = Some(Instant::now());
        if manual {
            self.update_status = Some("Checking…".into());
            self.push();
        }
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let key = sayzap_core::updates::embedded_public_key();
            let r = sayzap_core::updates::check(sayzap_core::RELEASES_REPO, sayzap_core::APP_VERSION, true, &key).map_err(|e| e.to_string());
            let _ = tx.send(Msg::Update(r));
        });
    }

    fn install_update(&mut self) {
        let Some(m) = self.update_manifest.clone() else { return };
        let kinds: &[&str] = if cfg!(target_os = "macos") {
            &["dmg"]
        } else if cfg!(windows) {
            &["nsis", "zip"]
        } else if std::env::var_os("APPIMAGE").is_some() {
            &["appimage", "deb"]
        } else {
            &["deb", "appimage"]
        };
        let Some(asset) = m.asset_for(sayzap_core::updates::current_os(), kinds).cloned() else {
            open_url(&m.release_url);
            return;
        };
        self.update_status = Some("Downloading the update…".into());
        self.push();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let r = download_verified(&asset.url, &asset.sha256);
            let _ = tx.send(Msg::UpdateDownloaded(r));
        });
    }

    // ------------------------------------------------------------------ misc

    fn check_permissions(&mut self, force: bool) {
        if !force && self.last_perm_check.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_perm_check = Instant::now();
        let ax = sayzap_platform::permissions().accessibility;
        let mic = mic_state();
        let changed = ax != self.accessibility || (mic != MicState::Unknown && mic != self.mic);
        if ax && !self.accessibility && self.watch.is_none() {
            self.accessibility = ax;
            self.restart_watcher();
        }
        self.accessibility = ax;
        if mic != MicState::Unknown {
            self.mic = mic;
        }
        if changed || force {
            self.push();
        }
    }

    fn on_tick(&mut self) {
        let t = now_ms();
        if let Some(action) = self.hold.feed(Input::Tick(t)) {
            self.on_action(action);
        }
        // Close a pre-roll that didn't become a dictation.
        if self.session.is_none() && !self.hold.is_active() {
            if let Some(since) = self.capture_since {
                if since.elapsed() > Duration::from_millis(700) {
                    self.stop_capture();
                }
            }
        }
        if let Some((secs, limit, too_long)) = self.session.as_ref().map(|s| (s.started.elapsed().as_secs(), s.limit, s.started.elapsed() > Duration::from_secs(600))) {
            self.elapsed.set(format!("{}:{:02}", secs / 60, secs % 60));
            if let Some(limit) = limit {
                let left = limit.saturating_sub(secs);
                if left == 0 {
                    self.end();
                } else if left <= 30 {
                    if let Some(h) = &self.ports.hud {
                        h.update(move |h, _| h.limit_left = Some(left));
                    }
                }
            }
            if too_long {
                self.end();
            }
        }
        if let Some(r) = &self.rewrite {
            if Instant::now() > r.deadline {
                let r = self.rewrite.take().expect("rewrite");
                log::warn!("rewrite timed out; using the rule-based text");
                self.deliver(r.id, r.tidied, r.raw, r.language);
            }
        }
        if let Some(f) = &self.finishing {
            if f.released.elapsed() > Duration::from_secs(45) && self.rewrite.is_none() {
                self.finishing = None;
                self.hud_error("Transcription took too long — try a shorter clip.");
            }
        }
        if let Some(at) = self.hud_hide_at {
            if Instant::now() >= at && self.session.is_none() && self.finishing.is_none() {
                self.hud_hide_at = None;
                if let Some(h) = &self.ports.hud {
                    h.hide();
                    h.update(|h, _| h.phase = Phase::Hidden);
                }
            }
        }
        if let Some(at) = self.engine_restart_at {
            if Instant::now() >= at {
                self.start_engine();
            }
        }
        self.check_permissions(false);
        if self.settings.check_updates && self.last_update_check.is_none_or(|t| t.elapsed() > Duration::from_secs(24 * 3600)) {
            // First check a minute after launch, then daily.
            if self.last_update_check.is_some() || self.engine_starts.front().is_some_and(|s| s.elapsed() > Duration::from_secs(60)) {
                self.check_updates(false);
            }
        }
    }

    fn on_msg(&mut self, m: Msg) {
        match m {
            Msg::Cmd(c) => self.on_cmd(c),
            Msg::Key(k) => self.on_key(k),
            Msg::Engine(ev) => self.on_engine(ev),
            Msg::DownloadProgress(id, done, total) => {
                if let Some((_, d)) = self.downloads.get_mut(&id) {
                    d.done = done;
                    d.total = total;
                }
                self.push();
            }
            Msg::DownloadDone(id, result) => {
                match result {
                    Ok(()) => {
                        self.downloads.remove(&id);
                        self.refresh_installed();
                        if id == "silero-vad" {
                            self.load_vad();
                        }
                        self.load_models();
                    }
                    Err(e) if e.contains("cancelled") => {
                        self.downloads.remove(&id);
                    }
                    Err(e) => {
                        if let Some((_, d)) = self.downloads.get_mut(&id) {
                            d.error = Some(e);
                        }
                    }
                }
                self.push();
            }
            Msg::Inserted { id, result, text } => self.on_inserted(id, result, text),
            Msg::MicError(e) => {
                self.mic = if e.contains("Privacy") || e.contains("permission") || e.contains("Allow") { MicState::Denied } else { self.mic };
                if self.session.is_some() {
                    self.session = None;
                }
                self.hold.session_ended();
                self.hud_error(&e);
                self.push();
            }
            Msg::MicPermission(p) => {
                self.mic = p;
                self.push();
            }
            Msg::Update(r) => {
                match r {
                    Ok(sayzap_core::updates::Check::UpToDate { latest }) => {
                        self.update = None;
                        self.update_status = Some(format!("You're up to date (latest: {latest})."));
                    }
                    Ok(sayzap_core::updates::Check::Available(m)) => {
                        self.update = Some(UpdateView { version: m.version.clone(), notes: m.notes.clone(), url: m.release_url.clone(), paid_upgrade: false });
                        self.update_manifest = Some(m);
                        self.update_status = None;
                    }
                    Ok(sayzap_core::updates::Check::NewMajor(m)) => {
                        self.update = Some(UpdateView { version: m.version.clone(), notes: m.notes.clone(), url: m.release_url.clone(), paid_upgrade: true });
                        self.update_status = None;
                    }
                    Err(e) => self.update_status = Some(format!("Couldn't check for updates: {e}")),
                }
                self.push();
            }
            Msg::UpdateDownloaded(r) => {
                match r {
                    Ok(path) => {
                        self.update_status = Some(format!("Downloaded and verified: {}", path.display()));
                        open_path(&path);
                    }
                    Err(e) => self.update_status = Some(format!("Update download failed: {e}")),
                }
                self.push();
            }
        }
    }
}

fn hud_edge(s: &Settings) -> rune::ScreenEdge {
    match s.hud_position {
        sayzap_core::settings::HudPosition::Top => rune::ScreenEdge::Top,
        sayzap_core::settings::HudPosition::Bottom => rune::ScreenEdge::Bottom,
    }
}

pub fn hud_edge_for(s: &Settings) -> rune::ScreenEdge {
    hud_edge(s)
}

fn mic_state() -> MicState {
    if cfg!(target_os = "macos") {
        match rune::Recorder::permission() {
            rune::MicPermission::Granted => MicState::Granted,
            rune::MicPermission::Denied | rune::MicPermission::Restricted => MicState::Denied,
            _ => MicState::Unknown,
        }
    } else {
        MicState::Unknown
    }
}

pub fn open_url(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("/usr/bin/open").arg(url).spawn();
    #[cfg(windows)]
    let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

pub fn open_path(path: &std::path::Path) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("/usr/bin/open").arg(path).spawn();
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(path).spawn();
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

/// Downloads an update installer to the Downloads folder and checks its SHA-256 from the signed
/// manifest before handing it to the OS.
fn download_verified(url: &str, sha256: &str) -> Result<std::path::PathBuf, String> {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    if !url.starts_with("https://") {
        return Err("refusing a non-HTTPS update URL".into());
    }
    let name = url.rsplit('/').next().unwrap_or("Sayzap-update").to_string();
    let dir = dirs::download_dir().unwrap_or_else(std::env::temp_dir);
    let dest = dir.join(&name);
    let agent: ureq::Agent = ureq::Agent::config_builder().user_agent(concat!("Sayzap/", env!("CARGO_PKG_VERSION"), " (updater)")).build().into();
    let resp = agent.get(url).call().map_err(|e| e.to_string())?;
    let mut reader = resp.into_body().into_reader();
    let tmp = dest.with_extension("part");
    let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
    }
    drop(file);
    if hex::encode(hasher.finalize()) != sha256.to_lowercase() {
        let _ = std::fs::remove_file(&tmp);
        return Err("the download didn't match the signed checksum".into());
    }
    std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    Ok(dest)
}

/// Whether this is an installed copy rather than a development build: `cargo run` binaries under a
/// `target/` folder (and runs with a throwaway `SAYZAP_HOME`) never register themselves to start
/// at login.
fn installed_build() -> bool {
    if std::env::var_os("SAYZAP_HOME").is_some() {
        return false;
    }
    let exe = std::env::current_exe().unwrap_or_default();
    !exe.components().any(|c| c.as_os_str() == "target")
}
