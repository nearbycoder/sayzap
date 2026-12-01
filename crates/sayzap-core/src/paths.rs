//! Where Sayzap keeps its files.
//!
//! | | macOS | Windows | Linux |
//! | --- | --- | --- | --- |
//! | config (settings, license) | `~/Library/Application Support/Sayzap` | `%APPDATA%\Sayzap` | `~/.config/sayzap` |
//! | data (models, history) | `~/Library/Application Support/Sayzap` | `%LOCALAPPDATA%\Sayzap` | `~/.local/share/sayzap` |
//! | logs | `~/Library/Logs/Sayzap` | `%LOCALAPPDATA%\Sayzap\logs` | `~/.local/state/sayzap` |
//!
//! `SAYZAP_HOME` overrides all three with one directory (tests, portable installs).

use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    pub config: PathBuf,
    pub data: PathBuf,
    pub logs: PathBuf,
}

impl Paths {
    pub fn resolve() -> Self {
        if let Some(home) = std::env::var_os("SAYZAP_HOME") {
            return Self::rooted(PathBuf::from(home));
        }
        // A `portable.txt` next to the executable keeps everything beside it (Windows zip).
        if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
            if dir.join("portable.txt").exists() {
                return Self::rooted(dir.join("SayzapData"));
            }
        }
        let name = if cfg!(target_os = "linux") { "sayzap" } else { "Sayzap" };
        let config = dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join(name);
        let data = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join(name);
        let logs = if cfg!(target_os = "macos") {
            dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")).join("Library/Logs/Sayzap")
        } else if cfg!(target_os = "windows") {
            data.join("logs")
        } else {
            dirs::state_dir().unwrap_or_else(|| data.clone()).join(name)
        };
        Self { config, data, logs }
    }

    pub fn rooted(root: PathBuf) -> Self {
        Self { config: root.join("config"), data: root.join("data"), logs: root.join("logs") }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.config.join("settings.json")
    }
    pub fn license_file(&self) -> PathBuf {
        self.config.join("license.json")
    }
    pub fn usage_file(&self) -> PathBuf {
        self.config.join("usage.json")
    }
    pub fn models_dir(&self) -> PathBuf {
        self.data.join("models")
    }
    pub fn history_file(&self) -> PathBuf {
        self.data.join("history.jsonl")
    }

    pub fn ensure(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.config)?;
        std::fs::create_dir_all(self.models_dir())?;
        std::fs::create_dir_all(&self.logs)?;
        Ok(())
    }
}
