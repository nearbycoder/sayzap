//! Client side of the engine sidecar: spawns `sayzap-engine`, frames requests onto its stdin and
//! turns its stdout into a channel of events. The engine's stderr goes to a log file.

use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use sayzap_proto::{self as proto, Event, Frame, Request};

pub struct EngineClient {
    child: Child,
    stdin: Arc<Mutex<ChildStdin>>,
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
    for up in [dir.parent().map(|p| p.join("release").join(name)), Some(dir.join(name))].into_iter().flatten() {
        if up.exists() {
            return Some(up);
        }
    }
    None
}

impl EngineClient {
    /// Starts the engine and sends `Hello`; the first event should be `Ready`.
    pub fn spawn(exe: &Path, log_file: Option<&Path>, notify: impl Fn() + Send + 'static) -> io::Result<Self> {
        let stderr = match log_file {
            Some(p) => {
                if let Some(dir) = p.parent() {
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
            const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
            let _ = BELOW_NORMAL_PRIORITY_CLASS;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn()?;
        let stdin = Arc::new(Mutex::new(child.stdin.take().expect("piped stdin")));
        let stdout = child.stdout.take().expect("piped stdout");
        let (tx, rx): (Sender<Event>, Receiver<Event>) = channel();
        std::thread::Builder::new().name("engine-events".into()).spawn(move || {
            let mut reader = BufReader::with_capacity(1 << 16, stdout);
            loop {
                match proto::read_frame(&mut reader) {
                    Ok(Some(Frame::Json(bytes))) => match serde_json::from_slice::<Event>(&bytes) {
                        Ok(ev) => {
                            if tx.send(ev).is_err() {
                                return;
                            }
                            notify();
                        }
                        Err(e) => log::warn!("engine sent an unreadable event: {e}"),
                    },
                    Ok(Some(Frame::Audio { .. })) => {}
                    Ok(None) | Err(_) => {
                        let _ = tx.send(Event::Error { id: None, message: "The speech engine stopped.".into(), fatal: true });
                        notify();
                        return;
                    }
                }
            }
        })?;
        let me = Self { child, stdin, events: rx };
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
pub struct EngineWriter(Arc<Mutex<ChildStdin>>);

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
