//! Headless UI tests: the real views driven through Rune's Runtime (no window, virtual clock).
//! They cover every screen in both themes, multiple window sizes and scales, the first-run guide,
//! legacy beta upgrade cleanup, zero paywall/license gating, error states, keyboard navigation
//! and screen-reader names.

use rune::{Env, Key, KeyEvent, Mods, Runtime};

use crate::scenes;
use crate::state::*;

fn rt_with(scene: fn(&mut Ui), dark: bool) -> Runtime<Ui> {
    rt_sized(scene, (960.0, 700.0), dark, 2.0)
}

fn rt_sized(scene: fn(&mut Ui), size: (f32, f32), dark: bool, scale: f32) -> Runtime<Ui> {
    let mut ui = Ui::new(sayzap_core::settings::Settings::default());
    scene(&mut ui);
    let mut rt = Runtime::new(ui, crate::ui::view, size, Env::new(dark, scale));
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
fn no_paywall_or_trial_ui_exists_anywhere() {
    let banned = ["trial", "buy sayzap", "license key", "free minutes", "$49", "$69", "stripe", "eula", "activate"];
    for (name, scene) in scenes::SCENES {
        let rt = open(*scene);
        let all_text = texts(&rt).to_lowercase();
        for term in banned {
            assert!(!all_text.contains(term), "scene {name:?} still contains paywall copy {term:?}: {all_text}");
        }
    }
    // Check tray menu too.
    let items = crate::tray::menu(&scenes::demo_snapshot(), &sayzap_core::settings::Settings::default());
    let tray_str = format!("{items:?}").to_lowercase();
    for term in banned {
        assert!(!tray_str.contains(term), "tray menu still contains paywall copy {term:?}: {tray_str}");
    }
}

#[test]
fn upgraded_beta_on_day_15_with_leftover_license_opens_ungated() {
    let dir = tempfile::tempdir().unwrap();
    let paths = sayzap_core::paths::Paths::rooted(dir.path().to_path_buf());
    paths.ensure().unwrap();

    // Simulate an installed v1.0.0-beta.1 on day 15 (trial expired, 5-minute daily allowance used up)
    // plus a leftover license.json file.
    let usage_path = paths.config.join("usage.json");
    let license_path = paths.config.join("license.json");
    std::fs::write(
        &usage_path,
        r#"{"first_run":"2026-11-01T00:00:00Z","day":"2026-12-01","seconds_today":300,"total_seconds":7200,"dictations":150}"#,
    )
    .unwrap();
    std::fs::write(&license_path, r#"{"key":"SZ1-OLD-BETA-TEST-KEY","activated_at":"2026-11-02T00:00:00Z"}"#).unwrap();

    let existing = sayzap_core::settings::Settings { onboarding_done: true, ..Default::default() };
    existing.save(&paths.settings_file()).unwrap();

    // Startup cleans up legacy beta files and opens straight into the full product.
    paths.cleanup_legacy_beta_files();
    assert!(!usage_path.exists(), "legacy usage.json should be quietly deleted");
    assert!(!license_path.exists(), "legacy license.json should be quietly deleted");

    let settings = sayzap_core::settings::Settings::load(&paths.settings_file());
    let mut ui = Ui::new(settings);
    assert!(ui.onboarding.is_none(), "returning beta user skips onboarding straight to main window");
    ui.snap = scenes::demo_snapshot();
    let mut rt = Runtime::new(ui, crate::ui::view, (960.0, 700.0), Env::new(false, 2.0));
    rt.frame(0.0);

    assert!(has(&rt, "page-home"), "opens directly onto Home");
    assert!(has(&rt, "start-dictation"), "dictation is immediately available");
    click(&mut rt, "start-dictation");
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::ToggleDictation)));
}

#[test]
fn about_page_and_settings_about_show_foss_metadata_and_updates() {
    let mut rt = open(scenes::about);
    let t = texts(&rt);
    assert!(t.contains(sayzap_core::APP_VERSION), "version missing on About: {t}");
    assert!(t.contains("Free and open source (MIT)"), "MIT notice missing on About: {t}");
    click(&mut rt, "source-code");
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::OpenUrl(u)) if u == sayzap_core::SOURCE_URL));
    click(&mut rt, "check-updates");
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::CheckUpdates)));

    let rt_settings = open(scenes::settings);
    let ts = texts(&rt_settings);
    assert!(ts.contains("Free and open source (MIT)"), "MIT notice missing in Settings About section: {ts}");
    assert!(ts.contains(sayzap_core::APP_VERSION), "version missing in Settings About section: {ts}");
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
    // Primary action opens privacy settings; secondary lets the user skip forward.
    click(&mut rt, "ob-next");
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::OpenPrivacy("microphone"))));
    click(&mut rt, "ob-secondary");
    assert_ne!(text_of(&rt, "ob-title"), "Microphone access is off");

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
        for (w, h) in [(780.0, 560.0), (960.0, 700.0), (1440.0, 900.0)] {
            for (dark, scale) in [(false, 1.0), (false, 2.0), (true, 2.0)] {
                let mut rt = rt_sized(*scene, (w, h), dark, scale);
                settle(&mut rt);
                for e in rt.elements().into_iter().filter(|e| !e.exiting && e.opacity > 0.01 && e.rect[2] > 0.0) {
                    let left = e.rect[0];
                    let right = e.rect[0] + e.rect[2];
                    assert!(
                        left >= -0.5 && right <= w + 0.5,
                        "{name} at {w}×{h} dark={dark} @{scale}x: {:?} ({}) spans x=[{left:.1}, {right:.1}] — {}",
                        e.key,
                        e.role,
                        e.path
                    );
                    if e.key.as_deref() == Some("page-title") {
                        assert!(e.rect[1] < 60.0, "{name} at {w}×{h} @{scale}x: page-title starts too low at y={:.1}", e.rect[1]);
                    }
                }
            }
        }
    }
}

#[test]
fn toggle_hotkey_error_persists_across_snapshots_and_shows_on_home() {
    let mut rt = open(scenes::home);
    rt.update(|ui, _| {
        ui.toggle_hotkey_error = Some("Couldn't use Ctrl+Alt+Space (used by Raycast).".into());
    });
    settle(&mut rt);
    assert_eq!(text_of(&rt, "status-text"), "Needs attention");
    assert!(text_of(&rt, "toggle-hotkey-note").contains("used by Raycast"));
    // Controller snapshot updates must not clear toggle_hotkey_error.
    rt.update(|ui, _| ui.snap = scenes::demo_snapshot());
    settle(&mut rt);
    assert!(has(&rt, "toggle-hotkey-note"));
}

#[test]
fn failed_download_shows_retry_on_home_and_models() {
    let mut rt = open(scenes::home);
    rt.update(|ui, _| {
        ui.snap.downloads.insert(
            "whisper-small".into(),
            DownloadView { done: 0, total: 190_085_487, error: Some("Network offline".into()) },
        );
    });
    settle(&mut rt);
    assert!(has(&rt, "dl-err-whisper-small"));
    click(&mut rt, "dl-retry-whisper-small");
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::Download(id)) if id == "whisper-small"));
}

#[test]
fn onboarding_models_waits_for_recommendation_before_continue() {
    let rt = open(|ui| {
        scenes::onboarding(ui, OnboardingStep::Models);
        ui.settings.stt_model.clear();
        ui.settings.llm_model.clear();
        ui.snap.recommendation = None;
        ui.snap.installed.clear();
    });
    assert_ne!(text_of(&rt, "ob-next"), "Continue", "empty model list must not be treated as all ready");
}

#[test]
fn styles_and_vocabulary_deduplicate_entries() {
    let mut rt = open(|ui| {
        scenes::styles(ui);
        ui.settings.app_rules.truncate(2);
        ui.rule_app = rune::TextEdit::new("slack");
        ui.rule_style = sayzap_core::styles::Style::Email;
    });
    settle(&mut rt);
    click(&mut rt, "rule-add-button");
    let count_before = read(&mut rt, |ui| ui.settings.app_rules.iter().filter(|r| r.matcher.eq_ignore_ascii_case("slack")).count());
    assert_eq!(count_before, 1);

    let mut rt = open(scenes::vocabulary);
    rt.update(|ui, _| ui.vocab_edit = rune::TextEdit::new("siobhán"));
    settle(&mut rt);
    click(&mut rt, "word-add-button");
    let siobhan_count = read(&mut rt, |ui| ui.settings.vocabulary.iter().filter(|w| w.to_lowercase() == "siobhán").count());
    assert_eq!(siobhan_count, 1, "Unicode case-insensitive duplicate should be ignored");

    rt.update(|ui, _| {
        ui.rep_from = rune::TextEdit::new("MY EMAIL");
        ui.rep_to = rune::TextEdit::new("new@example.com");
    });
    settle(&mut rt);
    click(&mut rt, "rep-add-button");
    let email_reps: Vec<String> = read(&mut rt, |ui| {
        ui.settings.replacements.iter().filter(|r| r.from.eq_ignore_ascii_case("my email")).map(|r| r.to.clone()).collect()
    });
    assert_eq!(email_reps, vec!["new@example.com".to_string()]);
}

#[test]
fn history_delete_emits_command_and_empty_disables_clear() {
    let mut rt = open(scenes::history);
    click(&mut rt, "entry-delete");
    assert!(matches!(sent(&mut rt).last(), Some(Cmd::HistoryDelete(_))));

    let mut rt = open(scenes::history_empty);
    let clear = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("history-clear")).expect("Clear all button");
    assert!(clear.disabled, "Clear all should be disabled when history is empty");
    let _ = &mut rt;
}

#[test]
fn update_download_progress_and_errors_stay_visible_when_update_available() {
    let mut rt = open(|ui| {
        scenes::about(ui);
        ui.snap.update = Some(UpdateView { version: "1.1.0".into(), notes: "Faster decoding".into(), url: "https://example.com".into() });
        ui.snap.update_status = Some("Downloading the update…".into());
        ui.snap.update_downloading = true;
    });
    assert!(text_of(&rt, "update-note").contains("Downloading the update…"));
    let btn = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("update-install")).expect("update button");
    assert!(btn.disabled, "Get the update button should be disabled while downloading");

    rt.update(|ui, _| {
        ui.page = Page::Settings;
        ui.snap.update_downloading = false;
        ui.snap.update_status = Some("Update download failed: timeout".into());
    });
    settle(&mut rt);
    assert!(texts(&rt).contains("Update download failed: timeout"));
}

#[test]
fn home_hint_respects_toggle_and_double_tap_settings() {
    let rt = open(|ui| {
        scenes::home(ui);
        ui.settings.toggle_hotkey.clear();
        ui.settings.double_tap_lock = false;
    });
    let hint = text_of(&rt, "hero-help");
    assert!(!hint.contains("Double-tap"), "double-tap hint should be omitted when disabled: {hint}");
    assert!(!hint.contains("to toggle"), "toggle hint should be omitted when shortcut is Off: {hint}");

    let rt_pending = open(|ui| {
        scenes::onboarding(ui, OnboardingStep::Models);
        ui.settings.stt_model.clear();
        ui.settings.llm_model.clear();
        ui.snap.recommendation = None;
        ui.snap.installed.clear();
    });
    let next_btn = rt_pending.elements().into_iter().find(|e| e.key.as_deref() == Some("ob-next")).expect("ob-next");
    assert!(next_btn.disabled, "Onboarding Models button should be disabled while checking computer");
}
