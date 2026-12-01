//! A tiny file logger (no dependencies): `sayzap.log` in the logs folder, rotated at 2 MB.
//! Logs hold timings and errors only — never dictated text or audio.

use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

struct FileLogger {
    file: Mutex<Option<std::fs::File>>,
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
        let line = format!("{} {:<5} {}: {}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"), record.level(), record.target(), record.args());
        if self.echo {
            eprint!("{line}");
        }
        if let Ok(mut f) = self.file.lock() {
            if let Some(f) = f.as_mut() {
                let _ = f.write_all(line.as_bytes());
            }
        }
    }

    fn flush(&self) {}
}

pub fn init(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join("sayzap.log");
    if std::fs::metadata(&path).map(|m| m.len() > 2 * 1024 * 1024).unwrap_or(false) {
        let _ = std::fs::rename(&path, dir.join("sayzap.1.log"));
    }
    let file = std::fs::OpenOptions::new().create(true).append(true).open(&path).ok();
    let logger = Box::leak(Box::new(FileLogger { file: Mutex::new(file), echo: cfg!(debug_assertions) || std::env::var_os("SAYZAP_LOG_STDERR").is_some() }));
    if log::set_logger(logger).is_ok() {
        log::set_max_level(log::LevelFilter::Debug);
    }
    log::info!("Sayzap {} starting on {} ({})", sayzap_core::APP_VERSION, sayzap_platform::sysinfo::os_description(), std::env::consts::ARCH);
}
