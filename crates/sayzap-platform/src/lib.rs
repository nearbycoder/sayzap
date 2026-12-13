//! OS integration for Sayzap.
//!
//! | | macOS | Windows | Linux X11 | Linux Wayland |
//! | --- | --- | --- | --- | --- |
//! | Hold-to-talk keys | CGEventTap (Accessibility) | WH_KEYBOARD_LL hook | XInput2 raw events | GlobalShortcuts portal |
//! | Typing | CGEvent unicode strings | SendInput unicode | XTest | RemoteDesktop portal keysyms |
//! | Paste fallback | NSPasteboard + ⌘V, restored | Clipboard + Ctrl+V, restored | clipboard + XTest Ctrl+V | clipboard, then guidance |
//! | Focused app | NSWorkspace (+AX title) | foreground window process | _NET_ACTIVE_WINDOW | — |
//! | Launch at login | LaunchAgent | HKCU Run key | XDG autostart | XDG autostart |

pub mod audio;
pub mod keys;
pub mod sound;
pub mod sysinfo;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
pub mod windows;

use sayzap_core::settings::InsertMethod;
use sayzap_core::styles::AppInfo;

pub use keys::{HotkeySpec, KeyInput, WatchError};

/// How a text insertion went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inserted {
    Typed,
    Pasted,
    /// Couldn't reach the app; the text was left on the clipboard for the user to paste.
    Clipboard,
}

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum InsertError {
    #[error("Sayzap needs Accessibility permission to type into other apps.")]
    NeedsAccessibility,
    #[error("A password field has secure input on, so nothing can be typed into it.")]
    SecureInput,
    #[error("That app is running as administrator, so Windows blocks typing into it. Run Sayzap as administrator too, or paste from History.")]
    Elevated,
    #[error("Couldn't type into that app: {0}")]
    Failed(String),
}

/// Inserts `text` into the focused app.
pub fn insert_text(text: &str, method: &InsertMethod, restore_clipboard: bool, app: Option<&AppInfo>) -> Result<Inserted, InsertError> {
    if text.is_empty() {
        return Ok(Inserted::Typed);
    }
    #[cfg(target_os = "macos")]
    return macos::insert::insert(text, method, restore_clipboard, app);
    #[cfg(windows)]
    return windows::insert::insert(text, method, restore_clipboard, app);
    #[cfg(target_os = "linux")]
    return linux::insert::insert(text, method, restore_clipboard, app);
    #[allow(unreachable_code)]
    {
        let _ = (method, restore_clipboard, app);
        Err(InsertError::Failed("unsupported platform".into()))
    }
}

/// Puts text on the clipboard (History → Copy, and the last-resort fallback).
pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return macos::insert::set_clipboard_text(text);
    #[cfg(windows)]
    return windows::insert::set_clipboard_text(text);
    #[cfg(target_os = "linux")]
    return linux::insert::set_clipboard_text(text);
    #[allow(unreachable_code)]
    {
        let _ = text;
        Err("unsupported platform".into())
    }
}

/// The app that will receive the text.
pub fn focused_app() -> Option<AppInfo> {
    #[cfg(target_os = "macos")]
    return macos::focus::focused_app();
    #[cfg(windows)]
    return windows::focus::focused_app();
    #[cfg(target_os = "linux")]
    return linux::focus::focused_app();
    #[allow(unreachable_code)]
    None
}

/// Starts watching for the hold-to-talk key. Events go to `sink` until the handle is dropped.
pub fn watch_hotkey(spec: &HotkeySpec, sink: crossbeam_channel::Sender<KeyInput>) -> Result<keys::WatchHandle, WatchError> {
    #[cfg(target_os = "macos")]
    return macos::keys::watch(spec, sink);
    #[cfg(windows)]
    return windows::keys::watch(spec, sink);
    #[cfg(target_os = "linux")]
    return linux::keys::watch(spec, sink);
    #[allow(unreachable_code)]
    {
        let _ = (spec, sink);
        Err(WatchError::Unsupported("this platform".into()))
    }
}

/// Registers or removes "launch at login".
pub fn set_launch_at_login(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    return macos::autostart::set(enabled, &exe);
    #[cfg(windows)]
    return windows::autostart::set(enabled, &exe);
    #[cfg(target_os = "linux")]
    return linux::autostart::set(enabled, &exe);
    #[allow(unreachable_code)]
    {
        let _ = (enabled, exe);
        Err("unsupported platform".into())
    }
}

/// What kind of desktop session this is (Linux matters most).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    MacOS,
    Windows,
    X11,
    Wayland,
}

pub fn session() -> Session {
    static SESSION: std::sync::OnceLock<Session> = std::sync::OnceLock::new();
    *SESSION.get_or_init(|| {
        if cfg!(target_os = "macos") {
            Session::MacOS
        } else if cfg!(windows) {
            Session::Windows
        } else if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v.eq_ignore_ascii_case("wayland"))
        {
            Session::Wayland
        } else {
            Session::X11
        }
    })
}

/// Permissions Sayzap needs, and whether it has them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionStatus {
    /// macOS Accessibility (typing into other apps, hold-to-talk keys). Always true elsewhere.
    pub accessibility: bool,
}

pub fn permissions() -> PermissionStatus {
    #[cfg(target_os = "macos")]
    return PermissionStatus { accessibility: macos::perms::accessibility_trusted() };
    #[allow(unreachable_code)]
    PermissionStatus { accessibility: true }
}

/// Opens the right System Settings pane (macOS) — Accessibility or Microphone.
pub fn open_privacy_settings(pane: PrivacyPane) {
    #[cfg(target_os = "macos")]
    macos::perms::open_settings(pane);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let uri = match pane {
            PrivacyPane::Microphone => "ms-settings:privacy-microphone",
            PrivacyPane::Accessibility | PrivacyPane::InputMonitoring => "ms-settings:easeofaccess",
        };
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", uri])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(target_os = "linux")]
    let _ = pane;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrivacyPane {
    Accessibility,
    Microphone,
    InputMonitoring,
}

/// Asks macOS to show the Accessibility prompt (adds the app to the list).
pub fn request_accessibility() -> bool {
    #[cfg(target_os = "macos")]
    return macos::perms::request_accessibility();
    #[allow(unreachable_code)]
    true
}

/// OS microphone authorization state (checked natively on macOS; `Unknown` on platforms without
/// a preflight permission API).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MicPermission {
    Unknown,
    Granted,
    Denied,
}

/// Queries microphone authorization without opening an audio stream.
pub fn microphone_permission() -> MicPermission {
    #[cfg(target_os = "macos")]
    return macos::perms::microphone_permission();
    #[allow(unreachable_code)]
    MicPermission::Unknown
}

/// Prompts for microphone access on macOS and invokes `cb` with the outcome.
pub fn request_microphone_permission(cb: impl FnOnce(MicPermission) + Send + 'static) {
    #[cfg(target_os = "macos")]
    {
        macos::perms::request_microphone_permission(cb);
    }
    #[cfg(not(target_os = "macos"))]
    {
        cb(MicPermission::Unknown);
    }
}
