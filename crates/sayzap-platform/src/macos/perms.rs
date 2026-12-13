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

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeAudio: *const objc2_foundation::NSString;
}

/// Queries macOS's TCC microphone authorization status without prompting or spinning up audio I/O.
pub fn microphone_permission() -> crate::MicPermission {
    use objc2::msg_send;
    use objc2::runtime::AnyClass;

    let Some(cls) = AnyClass::get(c"AVCaptureDevice") else {
        return crate::MicPermission::Unknown;
    };
    // SAFETY: `AVMediaTypeAudio` is a static NSString constant exported by AVFoundation;
    // `+[AVCaptureDevice authorizationStatusForMediaType:]` returns `AVAuthorizationStatus` (NSInteger).
    let status: isize = unsafe {
        let media_type = AVMediaTypeAudio;
        if media_type.is_null() {
            return crate::MicPermission::Unknown;
        }
        msg_send![cls, authorizationStatusForMediaType: media_type]
    };
    match status {
        3 => crate::MicPermission::Granted,
        1 | 2 => crate::MicPermission::Denied,
        _ => crate::MicPermission::Unknown,
    }
}

/// Triggers macOS's microphone permission prompt (if undetermined) and calls `cb` with the result.
pub fn request_microphone_permission(cb: impl FnOnce(crate::MicPermission) + Send + 'static) {
    use block2::{Block, RcBlock};
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, Bool};
    use std::sync::Mutex;

    let Some(cls) = AnyClass::get(c"AVCaptureDevice") else {
        cb(crate::MicPermission::Unknown);
        return;
    };
    // SAFETY: `AVMediaTypeAudio` is a static NSString constant exported by AVFoundation.
    let media_type = unsafe { AVMediaTypeAudio };
    if media_type.is_null() {
        cb(crate::MicPermission::Unknown);
        return;
    }
    let slot = Mutex::new(Some(cb));
    let block = RcBlock::new(move |granted: Bool| {
        if let Some(f) = slot.lock().ok().and_then(|mut g| g.take()) {
            f(if granted.as_bool() {
                crate::MicPermission::Granted
            } else {
                crate::MicPermission::Denied
            });
        }
    });
    let handler: &Block<dyn Fn(Bool)> = &block;
    // SAFETY: `+[AVCaptureDevice requestAccessForMediaType:completionHandler:]` copies the block
    // internally and invokes it once on an arbitrary queue with a BOOL.
    unsafe {
        let _: () = msg_send![cls, requestAccessForMediaType: media_type, completionHandler: handler];
    }
}
