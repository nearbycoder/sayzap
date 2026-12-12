//! The active window on X11 (Wayland doesn't tell apps which window is focused).

use sayzap_core::styles::AppInfo;

pub fn focused_app() -> Option<AppInfo> {
    // On Wayland, XWayland sets DISPLAY but `_NET_ACTIVE_WINDOW` only reports the stale
    // last-focused X11 window (never native Wayland apps), so always return None.
    if crate::session() == crate::Session::Wayland {
        return None;
    }
    let (class, title, pid) = super::x11::active_window()?;
    Some(AppInfo { id: class.clone(), name: class, window_title: title, pid })
}
