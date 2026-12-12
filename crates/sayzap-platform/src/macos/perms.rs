//! Accessibility permission (needed to post keystrokes and to watch the hold-to-talk key).

use super::ffi::*;
use crate::PrivacyPane;

pub fn accessibility_trusted() -> bool {
    // SAFETY: argument-less query; Apple's Boolean is non-zero when true.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// Shows macOS's "would like to control this computer" prompt, which also adds Sayzap to the
/// Accessibility list so the user only has to flip the switch.
pub fn request_accessibility() -> bool {
    // SAFETY: a one-entry CF dictionary built from CF constants; released after the call.
    unsafe {
        let keys = [kAXTrustedCheckOptionPrompt as CFTypeRef];
        let values = [kCFBooleanTrue];
        let dict = CFDictionaryCreate(std::ptr::null(), keys.as_ptr(), values.as_ptr(), 1, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
        let trusted = AXIsProcessTrustedWithOptions(dict) != 0;
        if !dict.is_null() {
            CFRelease(dict);
        }
        trusted
    }
}

pub fn open_settings(pane: PrivacyPane) {
    let anchor = match pane {
        PrivacyPane::Accessibility => "Privacy_Accessibility",
        PrivacyPane::Microphone => "Privacy_Microphone",
        PrivacyPane::InputMonitoring => "Privacy_ListenEvent",
    };
    let url = format!("x-apple.systempreferences:com.apple.preference.security?{anchor}");
    // Reap `/usr/bin/open` on a tiny helper thread so it never leaves a zombie child process.
    if let Ok(mut child) = std::process::Command::new("/usr/bin/open").arg(url).spawn() {
        let _ = std::thread::Builder::new().name("reap-open".into()).spawn(move || {
            let _ = child.wait();
        });
    }
}

pub fn secure_input_enabled() -> bool {
    // SAFETY: argument-less query; Apple's Boolean is non-zero when true.
    unsafe { IsSecureEventInputEnabled() != 0 }
}
