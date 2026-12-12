//! The frontmost app (for per-app styles), with its focused window's title via Accessibility.

use std::sync::OnceLock;

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;
use sayzap_core::styles::AppInfo;

use super::ffi::*;

pub fn focused_app() -> Option<AppInfo> {
    autoreleasepool(|_| {
        let ws = NSWorkspace::sharedWorkspace();
        let app = ws.frontmostApplication()?;
        let id = app.bundleIdentifier().map(|s| s.to_string()).unwrap_or_default();
        let name = app.localizedName().map(|s| s.to_string()).unwrap_or_default();
        let raw_pid = app.processIdentifier();
        let pid = u32::try_from(raw_pid).ok().filter(|&p| p > 0);
        let window_title = if raw_pid > 0 && super::perms::accessibility_trusted() {
            window_title(raw_pid).unwrap_or_default()
        } else {
            String::new()
        };
        Some(AppInfo { id, name, window_title, pid })
    })
}

fn ax_focused_window_attr() -> CFStringRef {
    static ATTR: OnceLock<StaticCfString> = OnceLock::new();
    ATTR.get_or_init(|| static_cfstring("AXFocusedWindow")).0
}

fn ax_title_attr() -> CFStringRef {
    static ATTR: OnceLock<StaticCfString> = OnceLock::new();
    ATTR.get_or_init(|| static_cfstring("AXTitle")).0
}

fn window_title(pid: i32) -> Option<String> {
    // SAFETY: AX calls on an element we create and release; returned values are released by `Cf`.
    unsafe {
        let app = Cf(AXUIElementCreateApplication(pid) as CFTypeRef);
        if app.0.is_null() {
            return None;
        }
        AXUIElementSetMessagingTimeout(app.0 as AXUIElementRef, 0.25);
        let mut window: CFTypeRef = std::ptr::null();
        if AXUIElementCopyAttributeValue(app.0 as AXUIElementRef, ax_focused_window_attr(), &mut window) != 0 || window.is_null() {
            return None;
        }
        let window = Cf(window);
        // Bound the child window query too so unresponsive apps never stall up to the 6 s default.
        AXUIElementSetMessagingTimeout(window.0 as AXUIElementRef, 0.25);
        let mut title: CFTypeRef = std::ptr::null();
        if AXUIElementCopyAttributeValue(window.0 as AXUIElementRef, ax_title_attr(), &mut title) != 0 || title.is_null() {
            return None;
        }
        let title = Cf(title);
        string_from_cf(title.0)
    }
}
