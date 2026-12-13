//! User settings, persisted as JSON in the config directory.

use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::styles::{AppRule, Style};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InsertMethod {
    /// Type it, or paste when typing isn't reliable for that app or the text is long.
    Auto,
    /// Always simulate typing (never touches the clipboard).
    Type,
    /// Always paste via the clipboard (restoring the previous clipboard afterwards).
    Paste,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HudPosition {
    Top,
    Bottom,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GpuMode {
    Auto,
    Off,
}

/// A text replacement applied after transcription ("sayzap" → "Sayzap", "my addr" → an address).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Replacement {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub case_sensitive: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    /// Hold-to-talk key: a lone modifier ("rightctrl", "rightalt", "rightoption", "fn") or a chord
    /// ("ctrl+alt+space"). Empty disables it.
    pub ptt_hotkey: String,
    /// Press once to start, again to stop.
    pub toggle_hotkey: String,
    /// Double-tap the hold key to dictate hands-free until the next tap.
    pub double_tap_lock: bool,
    /// "auto" or an ISO code ("en", "de", …).
    pub language: String,
    pub stt_model: String,
    pub accuracy: sayzap_proto::Accuracy,
    pub live_preview: bool,
    pub gpu: GpuMode,
    /// Rule-based cleanup (fillers, spacing, capitalization). Always cheap.
    pub tidy: bool,
    /// Language-model cleanup/rewrites. Needs the LLM download.
    pub ai_cleanup: bool,
    pub llm_model: String,
    pub default_style: Style,
    pub app_rules: Vec<AppRule>,
    pub vocabulary: Vec<String>,
    pub replacements: Vec<Replacement>,
    /// "new line", "new paragraph" become line breaks.
    pub spoken_commands: bool,
    pub insert_method: InsertMethod,
    pub restore_clipboard: bool,
    pub trailing_space: bool,
    pub hud_position: HudPosition,
    pub sounds: bool,
    pub history_enabled: bool,
    /// Delete history entries older than this many days (None keeps everything).
    pub history_retention_days: Option<u32>,
    pub launch_at_login: bool,
    pub check_updates: bool,
    pub theme: Theme,
    pub onboarding_done: bool,
    /// Input device name; None follows the system default.
    pub mic_device: Option<String>,
}

pub const SETTINGS_VERSION: u32 = 1;

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            ptt_hotkey: default_ptt().into(),
            toggle_hotkey: default_toggle().into(),
            double_tap_lock: true,
            language: "auto".into(),
            stt_model: String::new(),
            accuracy: sayzap_proto::Accuracy::Fast,
            live_preview: true,
            gpu: GpuMode::Auto,
            tidy: true,
            ai_cleanup: true,
            llm_model: String::new(),
            default_style: Style::Clean,
            app_rules: crate::styles::default_rules(),
            vocabulary: Vec::new(),
            replacements: Vec::new(),
            spoken_commands: true,
            insert_method: InsertMethod::Auto,
            restore_clipboard: true,
            trailing_space: true,
            hud_position: HudPosition::Bottom,
            sounds: true,
            history_enabled: true,
            history_retention_days: Some(90),
            launch_at_login: true,
            check_updates: true,
            theme: Theme::System,
            onboarding_done: false,
            mic_device: None,
        }
    }
}

/// Hold-to-talk default per OS: a modifier you rarely use alone.
pub fn default_ptt() -> &'static str {
    if cfg!(target_os = "macos") { "rightoption" } else { "rightctrl" }
}

pub fn default_toggle() -> &'static str {
    "ctrl+alt+space"
}

impl Settings {
    /// Loads settings, falling back to defaults (and keeping a copy of an unreadable file).
    pub fn load(path: &Path) -> Self {
        match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice::<Settings>(&bytes) {
                Ok(mut s) => {
                    s.migrate();
                    s
                }
                Err(e) => {
                    log::warn!("settings unreadable ({e}); using defaults");
                    let _ = std::fs::copy(path, path.with_extension("json.bad"));
                    Settings::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(e) => {
                log::warn!("couldn't read settings at {} ({e}); using defaults", path.display());
                Settings::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        crate::write_atomic(path, &json)
    }

    fn migrate(&mut self) {
        self.version = SETTINGS_VERSION;
        self.vocabulary.retain(|w| !w.trim().is_empty());
        self.replacements.retain(|r| !r.from.trim().is_empty());
    }

    /// The whisper initial prompt: custom vocabulary as a short glossary. Whisper treats the
    /// prompt as preceding text, so spelling and punctuation in it steer the transcript.
    pub fn whisper_prompt(&self) -> Option<String> {
        let words: Vec<&str> = self.vocabulary.iter().map(|w| w.trim()).filter(|w| !w.is_empty()).take(60).collect();
        if words.is_empty() {
            return None;
        }
        Some(format!("Glossary: {}.", words.join(", ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_tolerates_missing_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let s = Settings {
            vocabulary: vec!["Sayzap".into(), "  ".into(), "Kubernetes".into()],
            language: "de".into(),
            ..Settings::default()
        };
        s.save(&path).unwrap();
        let back = Settings::load(&path);
        assert_eq!(back.language, "de");
        assert_eq!(back.vocabulary, vec!["Sayzap", "Kubernetes"]);
        std::fs::write(&path, r#"{"language":"fr"}"#).unwrap();
        let partial = Settings::load(&path);
        assert_eq!(partial.language, "fr");
        assert_eq!(partial.toggle_hotkey, default_toggle());
    }

    #[test]
    fn corrupt_file_falls_back_and_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, b"{not json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        assert!(path.with_extension("json.bad").exists());
    }

    #[test]
    fn glossary_prompt() {
        let mut s = Settings::default();
        assert_eq!(s.whisper_prompt(), None);
        s.vocabulary = vec!["Sayzap".into(), "Rune".into()];
        assert_eq!(s.whisper_prompt().unwrap(), "Glossary: Sayzap, Rune.");
    }
}
