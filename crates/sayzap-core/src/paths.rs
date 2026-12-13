//! Where Sayzap keeps its files.
//!
//! | | macOS | Windows | Linux |
//! | --- | --- | --- | --- |
//! | config (settings) | `~/Library/Application Support/Sayzap` | `%APPDATA%\Sayzap` | `~/.config/sayzap` |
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
        if let Some(home) = std::env::var_os("SAYZAP_HOME").filter(|v| !v.is_empty()) {
            return Self::rooted(PathBuf::from(home));
        }
        // A `portable.txt` next to the executable keeps everything beside it (Windows zip).
        if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf()))
            && dir.join("portable.txt").exists()
        {
            return Self::rooted(dir.join("SayzapData"));
        }
        let name = if cfg!(target_os = "linux") { "sayzap" } else { "Sayzap" };
        let config = dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join(name);
        let data = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join(name);
        let logs = if cfg!(target_os = "macos") {
            dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")).join("Library/Logs/Sayzap")
        } else if cfg!(target_os = "windows") {
            data.join("logs")
        } else {
            dirs::state_dir().map(|d| d.join(name)).unwrap_or_else(|| data.join("logs"))
        };
        Self { config, data, logs }
    }

    pub fn rooted(root: PathBuf) -> Self {
        Self { config: root.join("config"), data: root.join("data"), logs: root.join("logs") }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.config.join("settings.json")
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

    /// Quietly removes leftover beta-era config files (`license.json`, `usage.json`) from installs
    /// upgraded from pre-open-source betas. Leaves settings, history and models untouched.
    pub fn cleanup_legacy_beta_files(&self) {
        for name in ["license.json", "usage.json"] {
            let path = self.config.join(name);
            if path.exists() {
                match std::fs::remove_file(&path) {
                    Ok(()) => log::info!("cleaned up legacy beta file {}", path.display()),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => log::warn!("couldn't remove legacy file {}: {e}", path.display()),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_removes_leftover_beta_files_and_preserves_user_data() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::rooted(dir.path().to_path_buf());
        paths.ensure().unwrap();

        // Simulate an upgraded beta install on day 15 with an exhausted daily counter and a leftover license file.
        let legacy_usage = paths.config.join("usage.json");
        let legacy_license = paths.config.join("license.json");
        std::fs::write(&legacy_usage, r#"{"first_run":"2026-11-01T00:00:00Z","day":"2026-12-01","seconds_today":300,"total_seconds":9000,"dictations":42}"#).unwrap();
        std::fs::write(&legacy_license, r#"{"key":"SZ1-LEFTOVER-BETA-KEY","activated_at":"2026-11-05T00:00:00Z"}"#).unwrap();
        std::fs::write(paths.settings_file(), r#"{"onboarding_done":true,"sounds":false}"#).unwrap();
        std::fs::write(paths.history_file(), "{\"id\":1}\n").unwrap();

        paths.cleanup_legacy_beta_files();

        assert!(!legacy_usage.exists(), "legacy usage.json must be deleted on upgrade");
        assert!(!legacy_license.exists(), "legacy license.json must be deleted on upgrade");
        assert!(paths.settings_file().exists(), "settings.json must be preserved");
        assert!(paths.history_file().exists(), "history.jsonl must be preserved");

        let loaded = crate::settings::Settings::load(&paths.settings_file());
        assert!(loaded.onboarding_done);
        assert!(!loaded.sounds);
    }
}
