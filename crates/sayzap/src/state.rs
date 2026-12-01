//! The main window's state, the snapshot the controller pushes into it, and the commands the UI
//! sends back. The UI never does slow work itself: it sends a `Cmd` and renders the next
//! `Snapshot`.

use std::collections::BTreeMap;

use rune::TextEdit;
use sayzap_core::history::{Entry, Stats};
use sayzap_core::models::{Machine, Recommendation};
use sayzap_core::settings::Settings;
use sayzap_core::styles::Style;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Home,
    History,
    Styles,
    Vocabulary,
    Models,
    Settings,
    License,
    About,
}

impl Page {
    pub const ALL: [Page; 8] = [Page::Home, Page::History, Page::Styles, Page::Vocabulary, Page::Models, Page::Settings, Page::License, Page::About];

    pub fn title(self) -> &'static str {
        match self {
            Page::Home => "Home",
            Page::History => "History",
            Page::Styles => "Styles",
            Page::Vocabulary => "Vocabulary",
            Page::Models => "Models",
            Page::Settings => "Settings",
            Page::License => "License",
            Page::About => "About",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Page::Home => "nav-home",
            Page::History => "nav-history",
            Page::Styles => "nav-styles",
            Page::Vocabulary => "nav-vocabulary",
            Page::Models => "nav-models",
            Page::Settings => "nav-settings",
            Page::License => "nav-license",
            Page::About => "nav-about",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EngineStatus {
    pub running: bool,
    pub ready: bool,
    pub gpu_backend: Option<String>,
    pub gpu_name: Option<String>,
    /// Model ids currently loaded.
    pub stt: Option<String>,
    pub llm: Option<String>,
    pub vad: bool,
    /// Model ids being loaded right now.
    pub loading: Vec<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LicenseView {
    Trial { days_left: i64 },
    Free { seconds_left: u64 },
    Licensed { email: String, short_id: String, test: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct DownloadView {
    pub done: u64,
    pub total: u64,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MicState {
    #[default]
    Unknown,
    Granted,
    Denied,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LastResult {
    pub text: String,
    pub app: Option<String>,
    pub style: Style,
    pub inserted: bool,
    pub ms: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UpdateView {
    pub version: String,
    pub notes: String,
    pub url: String,
    pub paid_upgrade: bool,
}

/// Everything the controller knows that the window shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub engine: EngineStatus,
    pub license: Option<LicenseView>,
    pub installed: Vec<String>,
    pub downloads: BTreeMap<String, DownloadView>,
    pub machine: Option<Machine>,
    pub recommendation: Option<Recommendation>,
    pub stats: Stats,
    pub accessibility: bool,
    pub mic: MicState,
    pub hotkey_error: Option<String>,
    pub dictating: bool,
    pub last: Option<LastResult>,
    pub update: Option<UpdateView>,
    pub update_status: Option<String>,
    pub mic_devices: Vec<String>,
    pub bench: Option<String>,
    pub test_build: bool,
    pub session: String,
}

impl Snapshot {
    pub fn is_installed(&self, id: &str) -> bool {
        self.installed.iter().any(|i| i == id)
    }
    pub fn unlimited(&self) -> bool {
        !matches!(self.license, Some(LicenseView::Free { .. }))
    }
}

/// UI → controller.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    ApplySettings(Box<Settings>),
    /// Tray, toggle shortcut, or the in-app button.
    ToggleDictation,
    StopDictation,
    CancelDictation,
    Download(String),
    CancelDownload(String),
    DeleteModel(String),
    Activate(String),
    Deactivate,
    HistoryDelete(i64),
    HistoryClear,
    Copy(String),
    Bench,
    CheckUpdates,
    InstallUpdate,
    RequestAccessibility,
    RequestMicrophone,
    RefreshPermissions,
    OpenPrivacy(&'static str),
    OpenUrl(String),
    RevealLogs,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnboardingStep {
    Welcome,
    Microphone,
    Accessibility,
    Hotkey,
    Models,
    Try,
    Done,
}

impl OnboardingStep {
    pub fn steps() -> Vec<OnboardingStep> {
        let mut v = vec![OnboardingStep::Welcome, OnboardingStep::Microphone];
        if cfg!(target_os = "macos") {
            v.push(OnboardingStep::Accessibility);
        }
        v.extend([OnboardingStep::Hotkey, OnboardingStep::Models, OnboardingStep::Try, OnboardingStep::Done]);
        v
    }
}

/// Which pop-up (Select) is open, by key.
pub type OpenPopup = Option<String>;

pub struct Ui {
    pub page: Page,
    pub snap: Snapshot,
    pub settings: Settings,
    pub history: Vec<Entry>,
    pub history_query: TextEdit,
    pub license_edit: TextEdit,
    pub license_message: Option<(bool, String)>,
    /// Shown after deactivating, so the key can move to another machine.
    pub transfer_key: Option<String>,
    pub vocab_edit: TextEdit,
    pub rep_from: TextEdit,
    pub rep_to: TextEdit,
    pub rule_app: TextEdit,
    pub rule_style: Style,
    pub try_edit: TextEdit,
    pub onboarding: Option<OnboardingStep>,
    pub popup: OpenPopup,
    pub confirm_clear: bool,
    pub ctrl: Option<crossbeam_channel::Sender<Cmd>>,
    /// The last commands sent (headless tests assert on these).
    pub sent: Vec<Cmd>,
    pub app: Option<rune::AppHandle<Ui>>,
    pub toggle_shortcut: Option<rune::ShortcutId>,
    pub dark_override: Option<bool>,
}

impl Ui {
    pub fn new(settings: Settings) -> Self {
        Self {
            page: Page::Home,
            snap: Snapshot::default(),
            onboarding: (!settings.onboarding_done).then_some(OnboardingStep::Welcome),
            settings,
            history: Vec::new(),
            history_query: TextEdit::new(""),
            license_edit: TextEdit::new(""),
            license_message: None,
            transfer_key: None,
            vocab_edit: TextEdit::new(""),
            rep_from: TextEdit::new(""),
            rep_to: TextEdit::new(""),
            rule_app: TextEdit::new(""),
            rule_style: Style::Chat,
            try_edit: TextEdit::new(""),
            popup: None,
            confirm_clear: false,
            ctrl: None,
            sent: Vec::new(),
            app: None,
            toggle_shortcut: None,
            dark_override: None,
        }
    }

    pub fn send(&mut self, cmd: Cmd) {
        if let Some(tx) = &self.ctrl {
            let _ = tx.send(cmd.clone());
        }
        self.sent.push(cmd);
        if self.sent.len() > 64 {
            self.sent.remove(0);
        }
    }

    /// Saves and applies a settings change.
    pub fn change(&mut self, f: impl FnOnce(&mut Settings)) {
        let old_toggle = self.settings.toggle_hotkey.clone();
        f(&mut self.settings);
        if self.settings.toggle_hotkey != old_toggle {
            self.snap.hotkey_error = None;
            crate::shortcuts::register_toggle(self);
        }
        let s = Box::new(self.settings.clone());
        self.send(Cmd::ApplySettings(s));
    }

    pub fn popup_is(&self, key: &str) -> bool {
        self.popup.as_deref() == Some(key)
    }

    pub fn toggle_popup(&mut self, key: &str) {
        self.popup = if self.popup_is(key) { None } else { Some(key.to_string()) };
    }

    pub fn last_sent(&self) -> Option<&Cmd> {
        self.sent.last()
    }
}
