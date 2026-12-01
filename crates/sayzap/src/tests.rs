//! Headless UI tests: the real views driven through Rune's Runtime (no window, virtual clock).
//! They cover every screen in both themes, the first-run guide, trial expiry, buying and
//! activating (by paste and by deep link), error states, keyboard navigation and screen-reader
//! names.

use rune::{Env, Key, KeyEvent, Mods, Runtime, Tx};

use crate::scenes;
use crate::state::*;

const DEMO_KEY: &str = "SZ1-05D020B95KD800938NKRKAYDXW1H2RKNF5JQ4G35F1GPTW3CCMQ66VVDY4X4PNRJSKBGYXVD46EKFAVZGPE3F7AC9380EQV665DFJSDAANN5NEP5677RH8SA1ZY8TV8Q9KDCHV2PZCM64EVSH0Q9GPKJ6KV0038";

fn rt_with(scene: fn(&mut Ui), dark: bool) -> Runtime<Ui> {
    let mut ui = Ui::new(sayzap_core::settings::Settings::default());
    scene(&mut ui);
    let mut rt = Runtime::new(ui, crate::ui::view, (960.0, 700.0), Env::new(dark, 2.0));
    rt.frame(0.0);
    rt
}

fn open(scene: fn(&mut Ui)) -> Runtime<Ui> {
    rt_with(scene, false)
}

fn settle(rt: &mut Runtime<Ui>) {
    for i in 1..=4 {
        rt.frame(i as f64 * 0.25);
    }
}

fn click(rt: &mut Runtime<Ui>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element {key:?} — on screen: {}", texts(rt)));
    assert!((0.0..960.0).contains(&x) && (0.0..700.0).contains(&y), "{key:?} is outside the window at ({x}, {y})");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn press(rt: &mut Runtime<Ui>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    settle(rt);
}

fn texts(rt: &Runtime<Ui>) -> String {
    rt.elements().into_iter().filter(|e| !e.exiting).filter_map(|e| e.text).collect::<Vec<_>>().join(" | ")
}

fn has(rt: &Runtime<Ui>, key: &str) -> bool {
    rt.find(key).is_some()
}

/// The text an element shows: its own, or its children's (a note's message, a button's label).
fn text_of(rt: &Runtime<Ui>, key: &str) -> String {
    let all = rt.elements();
    let e = all.iter().find(|e| !e.exiting && e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no element {key:?} — on screen: {}", texts(rt)));
    if let Some(t) = &e.text {
        return t.clone();
    }
    let prefix = format!("{}/", e.path);
    let inner: Vec<String> = all.iter().filter(|c| !c.exiting && c.path.starts_with(&prefix)).filter_map(|c| c.text.clone()).collect();
    if inner.is_empty() { e.label.clone().unwrap_or_default() } else { inner.join(" ") }
}

fn label_of(rt: &Runtime<Ui>, key: &str) -> Option<String> {
    rt.elements().into_iter().find(|e| !e.exiting && e.key.as_deref() == Some(key)).and_then(|e| e.label)
}

/// Reads the state without re-rendering.
fn read<T>(rt: &mut Runtime<Ui>, f: impl FnOnce(&Ui) -> T) -> T {
    let mut out = None;
    rt.update_if(|ui, _| {
        out = Some(f(ui));
        false
    });
    out.unwrap()
}

fn sent(rt: &mut Runtime<Ui>) -> Vec<Cmd> {
    read(rt, |ui| ui.sent.clone())
}

fn focused_key(rt: &Runtime<Ui>) -> Option<String> {
    rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key)
}

#[test]
fn every_scene_builds_in_both_themes() {
    for (name, scene) in scenes::SCENES {
        for dark in [false, true] {
            let rt = rt_with(*scene, dark);
            assert!(rt.elements().len() > 10, "{name} rendered almost nothing");
            let a11y = rt.accessibility_json();
            assert!(a11y.to_string().len() > 100, "{name} has an accessibility tree");
        }
    }
}

#[test]
fn every_control_has_a_name_for_screen_readers() {
    for (name, scene) in scenes::SCENES {
        let rt = open(*scene);
        for e in rt.elements().into_iter().filter(|e| e.focusable && !e.inert && !e.exiting) {
            let spoken = e.label.clone().or(e.text.clone()).unwrap_or_default();
            assert!(!spoken.trim().is_empty(), "{name}: focusable {:?} ({}) has no accessible name", e.key, e.role);
        }
    }
}

#[test]
fn first_run_guide_goes_start_to_finish() {
    let mut rt = open(|ui| {
        scenes::base(ui);
        scenes::onboarding(ui, OnboardingStep::Welcome);
        ui.snap.mic = MicState::Granted;
        ui.snap.accessibility = true;
    });
    let steps = OnboardingStep::steps();
    let mut titles = Vec::new();
    for (i, _) in steps.iter().enumerate() {
        let progress = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("progress")).and_then(|e| e.label).unwrap();
        assert_eq!(progress, format!("Step {} of {}", i + 1, steps.len()));
        titles.push(text_of(&rt, "ob-title"));
        click(&mut rt, "ob-next");
    }
    assert_eq!(titles.first().map(String::as_str), Some("Say it. Zap. It's typed."));
    assert!(titles.contains(&"Hold a key, talk, let go".to_string()), "{titles:?}");
    assert!(titles.contains(&"Download your models".to_string()), "{titles:?}");
    // Finished: the guide is gone, the main window is up, and the choice is saved.
    assert!(!has(&rt, "onboarding"));
    assert!(has(&rt, "sidebar"));
    let (done, saved) = read(&mut rt, |ui| (ui.onboarding.is_none(), ui.settings.onboarding_done));
    assert!(done && saved);
    assert!(sent(&mut rt).iter().any(|c| matches!(c, Cmd::ApplySettings(s) if s.onboarding_done)));
}

#[test]
fn first_run_guide_back_and_skip() {
    let mut rt = open(|ui| {
        scenes::base(ui);
        scenes::onboarding(ui, OnboardingStep::Welcome);
        ui.snap.mic = MicState::Unknown;
    });
    click(&mut rt, "ob-next");
    assert_eq!(text_of(&rt, "ob-title"), "Let Sayzap hear you");
    // Asking for the microphone doesn't move on by itself; the system prompt answers first.
    click(&mut rt, "ob-next");
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::RequestMicrophone)));
    assert_eq!(text_of(&rt, "ob-title"), "Let Sayzap hear you");
    click(&mut rt, "ob-back");
    assert_eq!(text_of(&rt, "ob-title"), "Say it. Zap. It's typed.");
    click(&mut rt, "ob-next");
    click(&mut rt, "ob-secondary"); // Skip
    assert_ne!(text_of(&rt, "ob-title"), "Let Sayzap hear you");
}

#[test]
fn first_run_guide_handles_denied_permissions() {
    let mut rt = open(|ui| {
        scenes::base(ui);
        scenes::onboarding(ui, OnboardingStep::Microphone);
        ui.snap.mic = MicState::Denied;
    });
    assert_eq!(text_of(&rt, "ob-title"), "Microphone access is off");
    click(&mut rt, "ob-secondary");
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::OpenPrivacy("microphone"))));

    if cfg!(target_os = "macos") {
        let mut rt = rt_with(scenes::ob_accessibility, true);
        assert_eq!(text_of(&rt, "ob-title"), "Let Sayzap type for you");
        click(&mut rt, "ob-next");
        assert!(matches!(sent(&mut rt).last(), Some(Cmd::RequestAccessibility)));
    }
}

#[test]
fn first_run_guide_works_from_the_keyboard() {
    let mut rt = open(|ui| {
        scenes::base(ui);
        scenes::onboarding(ui, OnboardingStep::Welcome);
    });
    let mut reached = false;
    for _ in 0..12 {
        press(&mut rt, Key::Tab);
        if focused_key(&rt).as_deref() == Some("ob-next") {
            reached = true;
            break;
        }
    }
    assert!(reached, "Tab never reached the Get started button");
    press(&mut rt, Key::Enter);
    assert_ne!(text_of(&rt, "ob-title"), "Say it. Zap. It's typed.", "Enter on the focused button moves on");
}

#[test]
fn sidebar_is_keyboard_navigable() {
    let mut rt = open(scenes::home);
    let mut on_nav = false;
    for _ in 0..20 {
        press(&mut rt, Key::Tab);
        if focused_key(&rt).as_deref() == Some(Page::Home.key()) {
            on_nav = true;
            break;
        }
    }
    assert!(on_nav, "Tab reaches the sections list");
    press(&mut rt, Key::Down);
    assert_eq!(focused_key(&rt).as_deref(), Some(Page::History.key()), "arrow keys move within the list");
    press(&mut rt, Key::Enter);
    assert_eq!(read(&mut rt, |ui| ui.page), Page::History);
    assert!(has(&rt, "page-history"));
}

#[test]
fn every_page_opens_from_the_sidebar() {
    let mut rt = open(scenes::home);
    for page in Page::ALL {
        click(&mut rt, page.key());
        assert_eq!(read(&mut rt, |ui| ui.page), page);
        let a11y = rt.accessibility_json().to_string();
        assert!(a11y.contains(page.title()), "{page:?} is announced");
    }
}

#[test]
fn trial_then_free_plan_after_expiry() {
    let mut rt = open(scenes::license_trial);
    assert!(text_of(&rt, "status-title").starts_with("Free trial ·"));
    assert!(has(&rt, "buy-card"));
    assert_eq!(text_of(&rt, "price-now"), "$49");
    assert_eq!(text_of(&rt, "price-was"), "$69");
    assert_eq!(label_of(&rt, "price-was").as_deref(), Some("Regular price 69 dollars"), "the strikethrough is spoken as words");

    // The trial ran out: 5 free minutes a day, with a clear way to buy.
    rt.update(|ui, _| ui.snap.license = Some(LicenseView::Free { seconds_left: 132 }));
    settle(&mut rt);
    assert_eq!(text_of(&rt, "status-title"), "Free plan");
    assert!(text_of(&rt, "status-body").starts_with("2:12 of today's 5 free minutes left"));
    assert!(texts(&rt).contains("Free plan"), "the sidebar badge says so too");
    click(&mut rt, "buy");
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::OpenUrl(u)) if u == sayzap_core::BUY_URL));

    // Used up for today.
    rt.update(|ui, _| ui.snap.license = Some(LicenseView::Free { seconds_left: 0 }));
    settle(&mut rt);
    assert!(text_of(&rt, "status-body").starts_with("0:00 of today's"));
}

#[test]
fn activating_a_pasted_key() {
    let mut rt = open(scenes::license_trial);
    click(&mut rt, "activate-button");
    assert_eq!(read(&mut rt, |ui| ui.license_message.clone()), Some((false, "Paste your license key first.".to_string())));
    assert!(has(&rt, "license-message"));

    click(&mut rt, "license-input");
    rt.paste(format!("  {DEMO_KEY}\n"));
    settle(&mut rt);
    click(&mut rt, "activate-button");
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::Activate(k)) if k == DEMO_KEY));

    // The controller's answer shows up next to the field.
    rt.update(|ui, _| ui.license_message = Some((false, sayzap_license::LicenseError::BadSignature.to_string())));
    settle(&mut rt);
    assert_eq!(text_of(&rt, "license-message"), sayzap_license::LicenseError::BadSignature.to_string());
    rt.update(|ui, _| {
        ui.license_message = None;
        ui.snap.license = Some(LicenseView::Licensed { email: "buyer@example.com".into(), short_id: "SZ-0123-4567".into(), test: true });
    });
    settle(&mut rt);
    assert_eq!(text_of(&rt, "licensed-title"), "Sayzap is yours");
    assert!(text_of(&rt, "licensed-to").contains("buyer@example.com"));
    assert!(has(&rt, "test-chip"), "test keys are labeled as such");
    assert!(!has(&rt, "buy-card") && !has(&rt, "activate"));
}

#[test]
fn activation_link_from_the_receipt() {
    let link = sayzap_license::deep_link(DEMO_KEY);
    let mut rt = open(scenes::home);
    rt.update(|ui, tx: &mut Tx| crate::on_open_url(ui, &link, tx));
    settle(&mut rt);
    assert_eq!(read(&mut rt, |ui| ui.page), Page::License);
    assert_eq!(read(&mut rt, |ui| ui.license_edit.text.clone()), DEMO_KEY);
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::Activate(k)) if k == DEMO_KEY));

    // Anything else is ignored.
    for other in ["sayzap://settings", "https://example.com/activate?key=SZ1-0", "sayzap://activate?key=", "mailto:x@example.com"] {
        let mut rt = open(scenes::home);
        rt.update(|ui, tx: &mut Tx| crate::on_open_url(ui, other, tx));
        assert!(sent(&mut rt).is_empty(), "{other} did something");
        assert_eq!(read(&mut rt, |ui| ui.page), Page::Home);
    }
}

#[test]
fn deactivate_and_move_to_another_computer() {
    let mut rt = open(scenes::license_licensed);
    click(&mut rt, "deactivate");
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::Deactivate)));
    rt.update(|ui, _| {
        ui.snap.license = Some(LicenseView::Free { seconds_left: 300 });
        ui.transfer_key = Some(DEMO_KEY.into());
    });
    settle(&mut rt);
    assert_eq!(text_of(&rt, "transfer-key"), DEMO_KEY);
    click(&mut rt, "transfer-copy");
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::Copy(k)) if k == DEMO_KEY));
}

#[test]
fn missing_permissions_are_explained_with_a_fix() {
    let mut rt = open(scenes::home_needs_access);
    assert_eq!(text_of(&rt, "status-text"), "Needs attention");
    assert!(text_of(&rt, "mic-note").contains("microphone access is off"));
    click(&mut rt, "fix-mic");
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::OpenPrivacy("microphone"))));
    assert!(has(&rt, "ax-note"));
    click(&mut rt, "fix-ax");
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::RequestAccessibility)));
}

#[test]
fn engine_hotkey_and_download_errors_are_shown() {
    let mut rt = open(scenes::home);
    rt.update(|ui, _| ui.snap.engine.error = Some("The speech engine stopped; restarting…".into()));
    settle(&mut rt);
    assert_eq!(text_of(&rt, "status-text"), "The speech engine stopped; restarting…");

    rt.update(|ui, _| {
        ui.snap.engine.error = None;
        ui.snap.hotkey_error = Some("Ctrl+Alt+Space is taken by another app. Pick another shortcut in Settings.".into());
    });
    settle(&mut rt);
    assert!(text_of(&rt, "hotkey-note").contains("taken by another app"));

    let mut rt = open(scenes::models);
    rt.update(|ui, _| {
        ui.snap.downloads.clear();
        ui.snap.downloads.insert("whisper-small".into(), DownloadView { done: 1_000, total: 487_601_967, error: Some("Checksum mismatch — download it again.".into()) });
    });
    settle(&mut rt);
    assert!(texts(&rt).contains("Checksum mismatch"), "{}", texts(&rt));
}

#[test]
fn dictation_starts_and_stops_from_the_window() {
    let mut rt = open(scenes::home);
    assert_eq!(text_of(&rt, "start-dictation"), "Start dictation");
    click(&mut rt, "start-dictation");
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::ToggleDictation)));
    rt.update(|ui, _| ui.snap.dictating = true);
    settle(&mut rt);
    assert_eq!(text_of(&rt, "start-dictation"), "Stop dictation");
    assert_eq!(text_of(&rt, "status-text"), "Listening");
}

#[test]
fn history_search_and_clear_with_confirmation() {
    let mut rt = open(scenes::history);
    let all = rt.elements().into_iter().filter(|e| e.key.as_deref() == Some("entry-text")).count();
    assert!(all >= 3);
    rt.update(|ui, _| ui.history_query = rune::TextEdit::new("thursday"));
    settle(&mut rt);
    let shown: Vec<String> = rt.elements().into_iter().filter(|e| e.key.as_deref() == Some("entry-text")).filter_map(|e| e.text).collect();
    assert!(!shown.is_empty() && shown.len() < all);
    assert!(shown.iter().all(|t| t.to_lowercase().contains("thursday")), "{shown:?}");
    rt.update(|ui, _| ui.history_query = rune::TextEdit::new("zzz-nothing"));
    settle(&mut rt);
    assert!(has(&rt, "history-nomatch"));

    click(&mut rt, "history-clear");
    let a11y = rt.accessibility_json().to_string();
    assert!(a11y.contains("dialog"), "a confirmation dialog opens");
    click(&mut rt, "clear-cancel");
    assert!(!read(&mut rt, |ui| ui.confirm_clear));
    assert!(!sent(&mut rt).iter().any(|c| matches!(c, Cmd::HistoryClear)));
    click(&mut rt, "history-clear");
    click(&mut rt, "clear-confirm");
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::HistoryClear)));
}

#[test]
fn settings_changes_are_applied() {
    let mut rt = open(scenes::settings);
    let before = read(&mut rt, |ui| ui.settings.sounds);
    let switch = rt.elements().into_iter().find(|e| e.focusable && e.label.as_deref() == Some("Sounds")).expect("a Sounds switch");
    assert_eq!(switch.role, "switch");
    click(&mut rt, "sounds-toggle-switch");
    assert_eq!(read(&mut rt, |ui| ui.settings.sounds), !before);
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::ApplySettings(s)) if s.sounds == !before));
}

#[test]
fn hud_states_read_well() {
    use crate::hud::{Hud, Phase, Waveform};
    fn hud_rt(f: impl FnOnce(&mut Hud)) -> Runtime<Hud> {
        let mut h = Hud::new(Waveform::new(), rune::LiveText::new("0:03"));
        f(&mut h);
        let mut rt = Runtime::new(h, crate::hud::view, crate::hud::SIZE, Env::new(true, 2.0));
        rt.frame(0.0);
        rt
    }
    let hud_text = |rt: &Runtime<Hud>| rt.elements().into_iter().filter_map(|e| e.text).collect::<Vec<_>>().join(" | ");

    let rt = hud_rt(|h| h.phase = Phase::Listening);
    assert!(hud_text(&rt).contains("Listening…"));
    let rt = hud_rt(|h| {
        h.phase = Phase::Listening;
        h.partial = "move the launch to Wednesday".into();
        h.style = Some("Chat message".into());
    });
    let t = hud_text(&rt);
    assert!(t.contains("move the launch to Wednesday") && t.contains("Chat message"), "{t}");
    let partial = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("partial")).unwrap();
    assert!(partial.rect[2] > 300.0, "the live preview gets a full line ({:?})", partial.rect);

    let rt = hud_rt(|h| h.phase = Phase::Error("Didn't catch that — try again.".into()));
    assert!(hud_text(&rt).contains("Didn't catch that"));
    let a11y = rt.accessibility_json().to_string();
    assert!(a11y.contains("status"), "the HUD is a status region for screen readers");
    let rt = hud_rt(|h| h.phase = Phase::Hidden);
    assert!(hud_text(&rt).is_empty());
}


#[test]
fn nothing_spills_past_the_window_edge() {
    for (name, scene) in scenes::SCENES {
        for (w, h) in [(960.0, 700.0), (780.0, 560.0)] {
            let mut ui = Ui::new(sayzap_core::settings::Settings::default());
            scene(&mut ui);
            let mut rt = Runtime::new(ui, crate::ui::view, (w, h), Env::new(false, 2.0));
            rt.frame(0.0);
            settle(&mut rt);
            for e in rt.elements().into_iter().filter(|e| !e.exiting && e.opacity > 0.01 && e.rect[2] > 0.0) {
                let right = e.rect[0] + e.rect[2];
                assert!(right <= w + 0.5, "{name} at {w}×{h}: {:?} ({}) ends at x={right:.1} — {}", e.key, e.role, e.path);
            }
        }
    }
}
