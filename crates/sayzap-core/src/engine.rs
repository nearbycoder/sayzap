//! Client side of the engine sidecar: spawns `sayzap-engine`, frames requests onto its stdin and
//! turns its stdout into a channel or callback of events. The engine's stderr goes to a log file.

use std::io::{self, BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use sayzap_proto::{self as proto, Event, Frame, Request};

pub struct EngineClient {
    child: Child,
    stdin: Arc<Mutex<BufWriter<ChildStdin>>>,
    shutting_down: Arc<AtomicBool>,
    pub events: Receiver<Event>,
}

/// Where the engine binary lives: `SAYZAP_ENGINE`, else next to this executable (inside the
/// `.app` bundle on macOS that's `Contents/MacOS`), else the workspace's release build (dev).
pub fn locate() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SAYZAP_ENGINE") {
        return Some(PathBuf::from(p));
    }
    let name = if cfg!(windows) { "sayzap-engine.exe" } else { "sayzap-engine" };
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let beside = dir.join(name);
    if beside.exists() {
        return Some(beside);
    }
    // Development: target/{debug,release}/sayzap → prefer target/release/sayzap-engine.
    dir.parent().map(|p| p.join("release").join(name)).filter(|up| up.exists())
}

impl EngineClient {
    /// Starts the engine and sends `Hello`; the first event should be `Ready`.
    pub fn spawn(exe: &Path, log_file: Option<&Path>, notify: impl Fn() + Send + 'static) -> io::Result<Self> {
        let (tx, rx): (Sender<Event>, Receiver<Event>) = channel();
        Self::spawn_inner(exe, log_file, rx, move |ev| {
            if tx.send(ev).is_err() {
                return false;
            }
            notify();
            true
        })
    }

    /// Starts the engine and delivers every event directly to `on_event` on the stdout reader
    /// thread (avoiding an extra forwarding thread when the caller uses its own channel).
    pub fn spawn_with_handler(exe: &Path, log_file: Option<&Path>, on_event: impl FnMut(Event) -> bool + Send + 'static) -> io::Result<Self> {
        let (_tx, rx) = channel();
        Self::spawn_inner(exe, log_file, rx, on_event)
    }

    fn spawn_inner(exe: &Path, log_file: Option<&Path>, events: Receiver<Event>, mut on_event: impl FnMut(Event) -> bool + Send + 'static) -> io::Result<Self> {
        let stderr = match log_file {
            Some(p) => {
                if let Some(dir) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
                    std::fs::create_dir_all(dir)?;
                }
                Stdio::from(std::fs::OpenOptions::new().create(true).append(true).open(p)?)
            }
            None => Stdio::inherit(),
        };
        let mut cmd = Command::new(exe);
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(stderr);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn()?;
        let stdin = Arc::new(Mutex::new(BufWriter::with_capacity(8192, child.stdin.take().expect("piped stdin"))));
        let stdout = child.stdout.take().expect("piped stdout");
        let shutting_down = Arc::new(AtomicBool::new(false));
        let reader_stopping = Arc::clone(&shutting_down);
        std::thread::Builder::new().name("engine-events".into()).spawn(move || {
            let mut reader = BufReader::with_capacity(1 << 16, stdout);
            loop {
                match proto::read_frame(&mut reader) {
                    Ok(Some(Frame::Json(bytes))) => match serde_json::from_slice::<Event>(&bytes) {
                        Ok(ev) => {
                            if !on_event(ev) {
                                return;
                            }
                        }
                        Err(e) => log::warn!("engine sent an unreadable event: {e}"),
                    },
                    Ok(Some(Frame::Audio { .. })) => {}
                    Ok(None) => {
                        if !reader_stopping.load(Ordering::Acquire) {
                            let _ = on_event(Event::Error { id: None, message: "The speech engine stopped.".into(), fatal: true });
                        }
                        return;
                    }
                    Err(e) => {
                        if !reader_stopping.load(Ordering::Acquire) {
                            log::warn!("engine stdout frame error: {e}");
                            let _ = on_event(Event::Error { id: None, message: "The speech engine stopped.".into(), fatal: true });
                        }
                        return;
                    }
                }
            }
        })?;
        let me = Self { child, stdin, shutting_down, events };
        me.send(&Request::Hello { protocol: proto::PROTOCOL })?;
        Ok(me)
    }

    pub fn send(&self, req: &Request) -> io::Result<()> {
        let mut w = self.stdin.lock().unwrap_or_else(|e| e.into_inner());
        proto::write_json(&mut *w, req)
    }

    pub fn send_audio(&self, session: u64, samples: &[f32]) -> io::Result<()> {
        let mut w = self.stdin.lock().unwrap_or_else(|e| e.into_inner());
        proto::write_audio(&mut *w, session, samples)
    }

    /// A clonable handle for the audio thread.
    pub fn writer(&self) -> EngineWriter {
        EngineWriter(Arc::clone(&self.stdin))
    }

    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn shutdown(&mut self) {
        self.shutting_down.store(true, Ordering::Release);
        let _ = self.send(&Request::Shutdown);
        for _ in 0..20 {
            if !self.is_running() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// Blocks until an event matching `pred` arrives (tests and tools).
    pub fn wait_for(&self, timeout: std::time::Duration, mut pred: impl FnMut(&Event) -> bool) -> Option<Event> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let left = deadline.checked_duration_since(std::time::Instant::now())?;
            match self.events.recv_timeout(left) {
                Ok(ev) if pred(&ev) => return Some(ev),
                Ok(Event::Error { fatal: true, message, .. }) => {
                    log::error!("engine: {message}");
                    return None;
                }
                Ok(_) => {}
                Err(_) => return None,
            }
        }
    }
}

impl Drop for EngineClient {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[derive(Clone)]
pub struct EngineWriter(Arc<Mutex<BufWriter<ChildStdin>>>);

impl EngineWriter {
    pub fn audio(&self, session: u64, samples: &[f32]) -> io::Result<()> {
        let mut w = self.0.lock().unwrap_or_else(|e| e.into_inner());
        proto::write_audio(&mut *w, session, samples)
    }
    pub fn send(&self, req: &Request) -> io::Result<()> {
        let mut w = self.0.lock().unwrap_or_else(|e| e.into_inner());
        proto::write_json(&mut *w, req)
    }
}
