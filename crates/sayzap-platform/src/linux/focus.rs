//! The active window on X11 (Wayland doesn't tell apps which window is focused).

use sayzap_core::styles::AppInfo;

pub fn focused_app() -> Option<AppInfo> {
    if crate::session() == crate::Session::Wayland && std::env::var_os("DISPLAY").is_none() {
        return None;
    }
    let (class, title, pid) = super::x11::active_window()?;
    Some(AppInfo { id: class.clone(), name: class, window_title: title, pid })
}
