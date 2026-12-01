//! Typing and pasting into the focused app on macOS.

use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardTypeString, NSPasteboardWriting};
use objc2_foundation::{NSArray, NSData, NSString};
use sayzap_core::settings::InsertMethod;
use sayzap_core::styles::AppInfo;

use super::ffi::*;
use crate::{InsertError, Inserted};

/// Apps where synthetic typing is unreliable (remote desktops, VMs, some terminals and games).
const PREFER_PASTE: &[&str] = &["com.microsoft.rdc", "com.parallels", "com.vmware", "org.virtualbox", "citrix", "com.utmapp", "com.teamviewer"];

pub fn insert(text: &str, method: &InsertMethod, restore: bool, app: Option<&AppInfo>) -> Result<Inserted, InsertError> {
    if !super::perms::accessibility_trusted() {
        // Without Accessibility macOS drops synthetic events; leave the text on the clipboard.
        set_clipboard_text(text).map_err(InsertError::Failed)?;
        return Err(InsertError::NeedsAccessibility);
    }
    if super::perms::secure_input_enabled() {
        return Err(InsertError::SecureInput);
    }
    let prefers_paste = app.is_some_and(|a| {
        let id = a.id.to_lowercase();
        PREFER_PASTE.iter().any(|p| id.contains(p))
    });
    let paste = match method {
        InsertMethod::Paste => true,
        InsertMethod::Type => false,
        // Newlines would act as Return (sending a chat message early); long text types slowly.
        InsertMethod::Auto => prefers_paste || text.contains('\n') || text.chars().count() > 240,
    };
    if paste {
        paste_text(text, restore)?;
        Ok(Inserted::Pasted)
    } else {
        type_text(text);
        Ok(Inserted::Typed)
    }
}

/// Posts the text as keyboard events carrying Unicode strings (≤ 20 UTF-16 units each, never
/// splitting a surrogate pair). Works in native, Electron and browser apps alike.
pub fn type_text(text: &str) {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut i = 0;
    // SAFETY: CG event creation/posting with valid pointers; each event is released after posting.
    unsafe {
        let source = CGEventSourceCreate(kCGEventSourceStatePrivate);
        while i < units.len() {
            let mut end = (i + 20).min(units.len());
            if end < units.len() && (0xD800..0xDC00).contains(&units[end - 1]) {
                end -= 1; // keep the high surrogate with its low half
            }
            for down in [true, false] {
                let ev = CGEventCreateKeyboardEvent(source, 0, down);
                if ev.is_null() {
                    continue;
                }
                CGEventSetFlags(ev, 0);
                CGEventKeyboardSetUnicodeString(ev, end - i, units[i..].as_ptr());
                CGEventSetIntegerValueField(ev, kCGEventSourceUserData, SAYZAP_EVENT_TAG);
                CGEventPost(kCGHIDEventTap, ev);
                CFRelease(ev as CFTypeRef);
            }
            i = end;
            std::thread::sleep(Duration::from_millis(2));
        }
        if !source.is_null() {
            CFRelease(source as CFTypeRef);
        }
    }
}

/// Posts ⌘V via HID system state (never overriding the Unicode string, which breaks AppKit
/// menu key-equivalent matching).
fn post_paste_shortcut() {
    // SAFETY: as in `type_text`.
    unsafe {
        let source = CGEventSourceCreate(kCGEventSourceStateHIDSystemState);
        for down in [true, false] {
            let ev = CGEventCreateKeyboardEvent(source, 9, down);
            if ev.is_null() {
                continue;
            }
            CGEventSetFlags(ev, kCGEventFlagMaskCommand);
            CGEventSetIntegerValueField(ev, kCGEventSourceUserData, SAYZAP_EVENT_TAG);
            CGEventPost(kCGHIDEventTap, ev);
            CFRelease(ev as CFTypeRef);
        }
        if !source.is_null() {
            CFRelease(source as CFTypeRef);
        }
    }
}

/// Every item and type on the pasteboard, as plain bytes (so it can cross threads).
type Snapshot = Vec<Vec<(String, Vec<u8>)>>;

fn snapshot(pb: &NSPasteboard) -> Snapshot {
    let Some(items) = pb.pasteboardItems() else { return Vec::new() };
    items
        .iter()
        .map(|item| {
            item.types()
                .iter()
                .filter_map(|ty| item.dataForType(&ty).map(|d| (ty.to_string(), d.to_vec())))
                .collect()
        })
        .collect()
}

fn restore_snapshot(pb: &NSPasteboard, snap: &Snapshot) {
    pb.clearContents();
    if snap.is_empty() {
        return;
    }
    let items: Vec<Retained<NSPasteboardItem>> = snap
        .iter()
        .map(|types| {
            let item = NSPasteboardItem::new();
            for (ty, data) in types {
                let ty = NSString::from_str(ty);
                let data = NSData::with_bytes(data);
                item.setData_forType(&data, &ty);
            }
            item
        })
        .collect();
    let objs: Vec<&ProtocolObject<dyn NSPasteboardWriting>> = items.iter().map(|i| ProtocolObject::from_ref(&**i)).collect();
    let array = NSArray::from_slice(&objs);
    pb.writeObjects(&array);
}

/// Puts `text` on the general pasteboard, marked transient so clipboard managers skip it.
fn put_transient(pb: &NSPasteboard, text: &str) -> isize {
    pb.clearContents();
    // SAFETY: reading an AppKit-provided constant.
    let string_type = unsafe { NSPasteboardTypeString };
    let item = NSPasteboardItem::new();
    item.setString_forType(&NSString::from_str(text), string_type);
    // nspasteboard.org conventions: don't record this in clipboard history.
    let empty = NSData::with_bytes(&[]);
    item.setData_forType(&empty, &NSString::from_str("org.nspasteboard.TransientType"));
    item.setData_forType(&empty, &NSString::from_str("org.nspasteboard.AutoGeneratedType"));
    let obj: &ProtocolObject<dyn NSPasteboardWriting> = ProtocolObject::from_ref(&*item);
    let array = NSArray::from_slice(&[obj]);
    pb.writeObjects(&array);
    pb.changeCount()
}

pub fn paste_text(text: &str, restore: bool) -> Result<(), InsertError> {
    let pb = NSPasteboard::generalPasteboard();
    let saved = restore.then(|| snapshot(&pb));
    let ours = put_transient(&pb, text);
    std::thread::sleep(Duration::from_millis(30));
    post_paste_shortcut();
    if let Some(saved) = saved {
        // Give the target app time to read the pasteboard, then put the user's clipboard back —
        // unless something else (the user, another app) changed it meanwhile.
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(600));
            let pb = NSPasteboard::generalPasteboard();
            if pb.changeCount() == ours {
                restore_snapshot(&pb, &saved);
            }
        });
    }
    Ok(())
}

pub fn set_clipboard_text(text: &str) -> Result<(), String> {
    let pb = NSPasteboard::generalPasteboard();
    pb.clearContents();
    // SAFETY: reading an AppKit-provided constant.
    let string_type = unsafe { NSPasteboardTypeString };
    if pb.setString_forType(&NSString::from_str(text), string_type) { Ok(()) } else { Err("the clipboard refused the text".into()) }
}

/// Current clipboard text (tests and diagnostics).
pub fn clipboard_text() -> Option<String> {
    let pb = NSPasteboard::generalPasteboard();
    // SAFETY: reading an AppKit-provided constant.
    let string_type = unsafe { NSPasteboardTypeString };
    pb.stringForType(string_type).map(|s| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Touches the real pasteboard, so it's opt-in: `cargo test -- --ignored pasteboard`.
    #[test]
    #[ignore = "uses the real system pasteboard"]
    fn pasteboard_snapshot_round_trips_every_type() {
        let pb = NSPasteboard::generalPasteboard();
        let before = snapshot(&pb);
        set_clipboard_text("sayzap clipboard test").unwrap();
        let snap = snapshot(&pb);
        put_transient(&pb, "transient");
        assert_eq!(clipboard_text().as_deref(), Some("transient"));
        restore_snapshot(&pb, &snap);
        assert_eq!(clipboard_text().as_deref(), Some("sayzap clipboard test"));
        restore_snapshot(&pb, &before);
    }
}
