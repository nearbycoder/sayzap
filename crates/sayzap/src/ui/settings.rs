//! Settings: keys, typing, feedback, audio, history and system integration.

use rune::{El, col};
use sayzap_core::settings::{HudPosition, InsertMethod, Theme};

use super::brand::*;
use crate::state::{Cmd, Ui};

/// Hold-to-talk choices per OS: (setting value, label).
pub fn ptt_options() -> Vec<(&'static str, String)> {
    let mut v: Vec<&str> = if cfg!(target_os = "macos") {
        vec!["rightoption", "rightcmd", "rightctrl", "fn", "ctrl+alt+space", "ctrl+shift+space"]
    } else if sayzap_platform::session() == sayzap_platform::Session::Wayland {
        // Wayland can only bind combinations (through the desktop's shortcut portal).
        vec!["ctrl+alt+space", "ctrl+shift+space", "super+alt+space"]
    } else {
        vec!["rightctrl", "rightalt", "rightshift", "ctrl+alt+space", "ctrl+shift+space", "f13"]
    };
    v.dedup();
    v.into_iter().map(|s| (s, super::home::hotkey_label(s))).collect()
}

pub fn toggle_options() -> Vec<(&'static str, String)> {
    let v = ["ctrl+alt+space", "ctrl+shift+space", "alt+shift+d", "ctrl+alt+d", "f14", ""];
    v.into_iter().map(|s| (s, if s.is_empty() { "Off".to_string() } else { super::home::hotkey_label(s) })).collect()
}

fn select(ui: &Ui, p: &Paint, overlays: &mut Vec<El>, key: &'static str, label: &str, options: Vec<(&'static str, String)>, current: &str, apply: fn(&mut Ui, &str)) -> El {
    let labels: Vec<String> = options.iter().map(|(_, l)| l.clone()).collect();
    let current_label = options.iter().find(|(v, _)| *v == current).map(|(_, l)| l.clone()).unwrap_or_else(|| current.to_string());
    rune_kit::Select::new(key, &labels)
        .label(label.to_string())
        .current(Some(&current_label))
        .width(210.0)
        .open(ui.popup_is(key))
        .on_toggle(move |ui: &mut Ui| ui.toggle_popup(key))
        .on_close(|ui: &mut Ui| ui.popup = None)
        .on_choose(move |ui: &mut Ui, v: &str, _| {
            ui.popup = None;
            if let Some((value, _)) = options.iter().find(|(_, l)| l == v) {
                apply(ui, value);
            }
        })
        .build(&p.k, overlays)
}

pub fn view(ui: &Ui, p: &Paint, overlays: &mut Vec<El>) -> El {
    let st = &ui.settings;
    let keys = section(p, "keys", "Keys", vec![
        row_item(p, "ptt-row", "Hold to talk", Some("Hold, speak, let go."), select(ui, p, overlays, "ptt", "Hold-to-talk key", ptt_options(), &st.ptt_hotkey, |ui, v| ui.change(|s| s.ptt_hotkey = v.into()))),
        row_item(p, "toggle-row", "Start / stop", Some("Press once to start, again to finish."), select(ui, p, overlays, "toggle", "Start/stop shortcut", toggle_options(), &st.toggle_hotkey, |ui, v| ui.change(|s| s.toggle_hotkey = v.into()))),
        toggle_row(p, "lock-toggle", "Double-tap for hands-free", Some("Tap the hold key twice to keep listening until the next tap."), st.double_tap_lock, |ui: &mut Ui| ui.change(|s| s.double_tap_lock = !s.double_tap_lock)),
    ]);

    let method_idx = match st.insert_method {
        InsertMethod::Auto => 0,
        InsertMethod::Type => 1,
        InsertMethod::Paste => 2,
    };
    let method = rune_kit::SegmentedControl::new(&["Automatic", "Type", "Paste"], Some(method_idx))
        .label("How text is inserted")
        .on_pick(|ui: &mut Ui, i, _| ui.change(|s| s.insert_method = match i {
            1 => InsertMethod::Type,
            2 => InsertMethod::Paste,
            _ => InsertMethod::Auto,
        }))
        .build(&p.k);
    let typing = section(p, "typing", "Typing", vec![
        row_item(p, "method-row", "Insert text by", Some("Automatic types short text and pastes long or multi-line text."), method),
        toggle_row(p, "restore-toggle", "Restore my clipboard after pasting", None, st.restore_clipboard, |ui: &mut Ui| ui.change(|s| s.restore_clipboard = !s.restore_clipboard)),
        toggle_row(p, "space-toggle", "Add a space after each dictation", None, st.trailing_space, |ui: &mut Ui| ui.change(|s| s.trailing_space = !s.trailing_space)),
    ]);

    let hud_pos = rune_kit::SegmentedControl::new(&["Top", "Bottom"], Some(if st.hud_position == HudPosition::Top { 0 } else { 1 }))
        .label("Floating bar position")
        .on_pick(|ui: &mut Ui, i, _| ui.change(|s| s.hud_position = if i == 0 { HudPosition::Top } else { HudPosition::Bottom }))
        .build(&p.k);
    let feedback = section(p, "feedback", "Feedback", vec![
        toggle_row(p, "sounds-toggle", "Sounds", Some("A soft blip when listening starts and stops."), st.sounds, |ui: &mut Ui| ui.change(|s| s.sounds = !s.sounds)),
        row_item(p, "hud-row", "Floating bar", None, hud_pos),
    ]);

    let mut mics: Vec<(&'static str, String)> = vec![("", "System default".to_string())];
    // Device names are dynamic; leak-free mapping through indices.
    let devices = ui.snap.mic_devices.clone();
    let current_mic = st.mic_device.clone().unwrap_or_default();
    let mic_labels: Vec<String> = std::iter::once("System default".to_string()).chain(devices.iter().cloned()).collect();
    let mic_current = if current_mic.is_empty() { "System default".to_string() } else { current_mic.clone() };
    mics.clear();
    let mic_select = rune_kit::Select::new("mic", &mic_labels)
        .label("Microphone")
        .current(Some(&mic_current))
        .width(240.0)
        .open(ui.popup_is("mic"))
        .on_toggle(|ui: &mut Ui| ui.toggle_popup("mic"))
        .on_close(|ui: &mut Ui| ui.popup = None)
        .on_choose(|ui: &mut Ui, v: &str, _| {
            ui.popup = None;
            let choice = (v != "System default").then(|| v.to_string());
            ui.change(|s| s.mic_device = choice);
        })
        .build(&p.k, overlays);
    let audio = section(p, "audio", "Audio", vec![row_item(p, "mic-row", "Microphone", None, mic_select)]);

    let retention = [("30", "30 days"), ("90", "90 days"), ("365", "1 year"), ("forever", "Forever")];
    let ret_current = match st.history_retention_days {
        Some(30) => "30",
        Some(90) => "90",
        Some(365) => "365",
        None => "forever",
        _ => "90",
    };
    let ret_opts: Vec<(&'static str, String)> = retention.iter().map(|(v, l)| (*v, (*l).to_string())).collect();
    let keep = select(ui, p, overlays, "retention", "Keep history for", ret_opts, ret_current, |ui, v| {
        let days = match v {
            "30" => Some(30),
            "90" => Some(90),
            "365" => Some(365),
            _ => None,
        };
        ui.change(|s| s.history_retention_days = days);
    });
    let history = section(p, "history-settings", "History", vec![
        toggle_row(p, "history-toggle", "Save dictation history", Some("Stored only on this computer."), st.history_enabled, |ui: &mut Ui| ui.change(|s| s.history_enabled = !s.history_enabled)),
        row_item(p, "retention-row", "Keep for", None, keep),
    ]);

    let theme_idx = match st.theme {
        Theme::System => 0,
        Theme::Light => 1,
        Theme::Dark => 2,
    };
    let theme = rune_kit::SegmentedControl::new(&["System", "Light", "Dark"], Some(theme_idx))
        .label("Appearance")
        .on_pick(|ui: &mut Ui, i, tx| {
            let t = match i {
                1 => Theme::Light,
                2 => Theme::Dark,
                _ => Theme::System,
            };
            tx.color_motion(rune::tok::motion::CALM);
            ui.change(|s| s.theme = t);
        })
        .build(&p.k);
    let system = section(p, "system", "System", vec![
        toggle_row(p, "login-toggle", "Open at login", Some("Sayzap waits quietly in the menu bar / tray."), st.launch_at_login, |ui: &mut Ui| ui.change(|s| s.launch_at_login = !s.launch_at_login)),
        toggle_row(p, "updates-toggle", "Check for updates", Some("Once a day, against GitHub Releases. Nothing about you is sent."), st.check_updates, |ui: &mut Ui| ui.change(|s| s.check_updates = !s.check_updates)),
        row_item(p, "theme-row", "Appearance", None, theme),
        row_item(p, "perm-row", "Permissions", Some(if ui.snap.accessibility { "Accessibility: allowed" } else { "Accessibility: not allowed yet" }), button(p, "perm-open", "Review", false, |ui: &mut Ui, _| ui.send(Cmd::RequestAccessibility))),
    ]);

    let about_status = ui
        .snap
        .update
        .as_ref()
        .map(|u| format!("Sayzap {} is available", u.version))
        .or_else(|| ui.snap.update_status.clone())
        .unwrap_or_else(|| format!("Version {} · Free and open source (MIT)", sayzap_core::APP_VERSION));
    let about_section = section(p, "about-settings", "About", vec![
        row_item(
            p,
            "about-version-row",
            &format!("Sayzap {}", sayzap_core::APP_VERSION),
            Some("Free and open source (MIT)"),
            button(p, "settings-source", "View source", false, |ui: &mut Ui, _| ui.send(Cmd::OpenUrl(sayzap_core::SOURCE_URL.into()))),
        ),
        row_item(
            p,
            "about-update-row",
            "Updates",
            Some(&about_status),
            if ui.snap.update.is_some() {
                cta(p, "settings-update-install", "Get the update", |ui: &mut Ui, _| ui.send(Cmd::InstallUpdate))
            } else {
                button(p, "settings-check-updates", "Check for updates", false, |ui: &mut Ui, _| ui.send(Cmd::CheckUpdates))
            },
        ),
    ]);

    let body = col().key("settings").w_full().gap(18.0).child(keys).child(typing).child(feedback).child(audio).child(history).child(system).child(about_section);
    page(p, "page-settings", "Settings", "Keys, typing behavior, audio, history, and updates.", body)
}
