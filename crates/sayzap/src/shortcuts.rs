//! The start/stop shortcut, registered through Rune's global shortcuts (Carbon on macOS,
//! RegisterHotKey on Windows, X11 grabs or the GlobalShortcuts portal on Linux).

use std::str::FromStr;

use sayzap_platform::HotkeySpec;

use crate::state::{Cmd, Ui};

pub fn register_toggle(ui: &mut Ui) {
    ui.toggle_hotkey_error = None;
    let Some(app) = ui.app.clone() else { return };
    if let Some(id) = ui.toggle_shortcut.take() {
        let _ = app.unregister_shortcut(id);
    }
    let spec = ui.settings.toggle_hotkey.trim();
    if spec.is_empty() {
        return;
    }
    let accel = match HotkeySpec::parse(spec).ok().and_then(|h| h.rune_accelerator()) {
        Some(a) => a,
        None => {
            log::warn!("toggle shortcut {spec:?} isn't a chord");
            ui.toggle_hotkey_error = Some(format!(
                "Couldn't use {} as the start/stop shortcut — pick a key combination in Settings.",
                super::ui::home::hotkey_label(spec)
            ));
            return;
        }
    };
    let shortcut = match rune::Shortcut::from_str(&accel) {
        Ok(s) => s,
        Err(e) => {
            log::warn!("toggle shortcut {accel:?}: {e:?}");
            ui.toggle_hotkey_error = Some(format!(
                "Couldn't use {} as the start/stop shortcut. Pick another in Settings.",
                super::ui::home::hotkey_label(spec)
            ));
            return;
        }
    };
    match app.register_shortcut_named(shortcut.clone(), "sayzap-toggle", "Sayzap: start or stop dictation", |ui: &mut Ui, _tx| {
        ui.send(Cmd::ToggleDictation);
    }) {
        Ok(id) => ui.toggle_shortcut = Some(id),
        Err(e) => {
            log::warn!("couldn't register {accel}: {e:?}");
            let owner = app.shortcut_owner(&shortcut).map(|o| format!(" (used by {o})")).unwrap_or_default();
            ui.toggle_hotkey_error = Some(format!(
                "Couldn't use {} as the start/stop shortcut{owner}. Pick another in Settings.",
                super::ui::home::hotkey_label(spec)
            ));
        }
    }
}
