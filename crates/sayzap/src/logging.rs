//! A tiny non-blocking file logger: `sayzap.log` in the logs folder, rotated at 2 MB even across
//! long-running sessions. Logs hold timings and errors only — never dictated text or audio.

use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use crossbeam_channel::{Sender, bounded};

const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

enum LogMsg {
    Line(String),
    Flush(Option<std::sync::mpsc::SyncSender<()>>),
}

struct FileLogger {
    tx: Sender<LogMsg>,
    echo: bool,
}

impl log::Log for FileLogger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info || (cfg!(debug_assertions) && m.target().starts_with("sayzap"))
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "{} {:<5} {}: {}\n",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
            record.level(),
            record.target(),
            record.args()
        );
        if self.echo {
            eprint!("{line}");
        }
        // Never block the UI, audio, or hotkey threads if disk I/O stalls.
        let _ = self.tx.try_send(LogMsg::Line(line));
    }

    fn flush(&self) {
        let (done_tx, done_rx) = std::sync::mpsc::sync_channel(1);
        if self.tx.try_send(LogMsg::Flush(Some(done_tx))).is_ok() {
            let _ = done_rx.recv_timeout(std::time::Duration::from_millis(250));
        }
    }
}

fn open_log(path: &Path, rotated: &Path) -> Option<(BufWriter<std::fs::File>, u64)> {
    let mut len = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if len > MAX_LOG_BYTES {
        let _ = std::fs::rename(path, rotated);
        len = 0;
    }
    let file = std::fs::OpenOptions::new().create(true).append(true).open(path).ok()?;
    Some((BufWriter::with_capacity(8192, file), len))
}

fn writer_loop(dir: PathBuf, rx: crossbeam_channel::Receiver<LogMsg>) {
    let path = dir.join("sayzap.log");
    let rotated = dir.join("sayzap.1.log");
    let mut state = open_log(&path, &rotated);
    while let Ok(msg) = rx.recv() {
        match msg {
            LogMsg::Line(line) => {
                let needs_rotate = state.as_ref().is_some_and(|(_, bytes)| *bytes + line.len() as u64 > MAX_LOG_BYTES);
                if needs_rotate {
                    if let Some((mut writer, _)) = state.take() {
                        let _ = writer.flush();
                    }
                    let _ = std::fs::rename(&path, &rotated);
                    state = open_log(&path, &rotated);
                }
                if let Some((writer, bytes)) = state.as_mut()
                    && writer.write_all(line.as_bytes()).is_ok()
                {
                    *bytes += line.len() as u64;
                    // Flush once the channel is caught up so logs stay fresh on disk.
                    if rx.is_empty() {
                        let _ = writer.flush();
                    }
                }
            }
            LogMsg::Flush(ack) => {
                if let Some((writer, _)) = state.as_mut() {
                    let _ = writer.flush();
                }
                if let Some(tx) = ack {
                    let _ = tx.send(());
                }
            }
        }
    }
    if let Some((mut writer, _)) = state {
        let _ = writer.flush();
    }
}

pub fn init(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let (tx, rx) = bounded::<LogMsg>(512);
    let dir_buf = dir.to_path_buf();
    let _ = std::thread::Builder::new().name("sayzap-log".into()).spawn(move || writer_loop(dir_buf, rx));
    let logger = Box::leak(Box::new(FileLogger {
        tx,
        echo: cfg!(debug_assertions) || std::env::var_os("SAYZAP_LOG_STDERR").is_some(),
    }));
    if log::set_logger(logger).is_ok() {
        log::set_max_level(if cfg!(debug_assertions) { log::LevelFilter::Debug } else { log::LevelFilter::Info });
    }
    log::info!("Sayzap {} starting on {} ({})", sayzap_core::APP_VERSION, sayzap_platform::sysinfo::os_description(), std::env::consts::ARCH);
}
