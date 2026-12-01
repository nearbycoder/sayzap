//! The frontmost app (for per-app styles), with its focused window's title via Accessibility.

use objc2_app_kit::NSWorkspace;
use sayzap_core::styles::AppInfo;

use super::ffi::*;

pub fn focused_app() -> Option<AppInfo> {
    let ws = NSWorkspace::sharedWorkspace();
    let app = ws.frontmostApplication()?;
    let id = app.bundleIdentifier().map(|s| s.to_string()).unwrap_or_default();
    let name = app.localizedName().map(|s| s.to_string()).unwrap_or_default();
    let pid = app.processIdentifier();
    let window_title = if super::perms::accessibility_trusted() { window_title(pid).unwrap_or_default() } else { String::new() };
    Some(AppInfo { id, name, window_title, pid: Some(pid as u32) })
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
        let attr = cfstring("AXFocusedWindow");
        if AXUIElementCopyAttributeValue(app.0 as AXUIElementRef, attr.0, &mut window) != 0 || window.is_null() {
            return None;
        }
        let window = Cf(window);
        let mut title: CFTypeRef = std::ptr::null();
        let attr = cfstring("AXTitle");
        if AXUIElementCopyAttributeValue(window.0 as AXUIElementRef, attr.0, &mut title) != 0 || title.is_null() {
            return None;
        }
        let title = Cf(title);
        string_from_cf(title.0)
    }
}

/// Whether Sayzap itself is frontmost (then insertion targets our own window).
pub fn sayzap_is_frontmost() -> bool {
    focused_app().is_some_and(|a| a.pid == Some(std::process::id()))
}
