//! Named demo states for headless renders (`--snap out.png --scene NAME`), the UI tests and the
//! website's screenshots. Each puts the window into one recognizable situation with sample data.

use chrono::{Duration, Utc};
use rune::TextEdit;
use sayzap_core::history::{Entry, Stats};
use sayzap_core::models::{Machine, Recommendation};
use sayzap_core::settings::Settings;
use sayzap_core::styles::Style;

use crate::state::*;

pub fn demo_snapshot() -> Snapshot {
    Snapshot {
        engine: EngineStatus {
            running: true,
            ready: true,
            gpu_backend: Some("Metal".into()),
            gpu_name: Some("Apple M4".into()),
            stt: Some("whisper-turbo".into()),
            llm: Some("qwen3.5-2b".into()),
            vad: true,
            loading: vec![],
            error: None,
        },
        license: Some(LicenseView::Trial { days_left: 12 }),
        installed: vec!["whisper-turbo".into(), "qwen3.5-2b".into(), "silero-vad".into(), "whisper-base".into()],
        downloads: Default::default(),
        machine: Some(Machine { ram_mb: 16 * 1024, cpu_threads: 10, gpu_backend: Some("Metal".into()), gpu_name: Some("Apple M4".into()), gpu_memory_mb: 0, unified_memory: true }),
        recommendation: Some(Recommendation { stt: "whisper-turbo", llm: Some("qwen3.5-2b"), reason: "16 GB memory, 10 CPU threads, Apple M4 (Metal)".into() }),
        stats: Stats { words_today: 1_284, dictations_today: 37, total_words: 48_912, total_audio_ms: 9_840_000, dictations: 1_406 },
        accessibility: true,
        mic: MicState::Granted,
        hotkey_error: None,
        dictating: false,
        last: Some(LastResult {
            text: "Hey Sam, the launch deck is ready for review. I moved the pricing slide to the end and tightened the demo script.".into(),
            app: Some("Slack".into()),
            style: Style::Chat,
            inserted: true,
            ms: 212,
        }),
        update: None,
        update_status: None,
        mic_devices: vec!["MacBook Pro Microphone".into(), "Studio Display Microphone".into()],
        bench: Some("8.0 s of audio transcribed in 236 ms (34× faster than real time)".into()),
        test_build: false,
        session: "MacOS".into(),
    }
}

pub fn demo_history() -> Vec<Entry> {
    let now = Utc::now();
    let mk = |mins: i64, text: &str, raw: &str, app: &str, style: Style, lang: &str| Entry {
        id: (now - Duration::minutes(mins)).timestamp_millis(),
        at: now - Duration::minutes(mins),
        text: text.into(),
        raw: raw.into(),
        app: Some(app.into()),
        style,
        language: Some(lang.into()),
        audio_ms: 6_000,
        inserted: true,
    };
    vec![
        mk(3, "Hey Sam, the launch deck is ready for review. I moved the pricing slide to the end and tightened the demo script.", "um hey sam the launch deck is uh ready for review", "Slack", Style::Chat, "en"),
        mk(18, "Hi Maria,\n\nThanks for the notes from yesterday. I'll send the revised draft by Thursday.\n\nBest,\nAlex", "hi maria thanks for the notes from yesterday I'll send the draft by friday no actually thursday best alex", "Mail", Style::Email, "en"),
        mk(64, "Retries the request three times with exponential backoff, then surfaces the last error.", "so this retries the request three times with exponential backoff and then surfaces the last error", "Code", Style::CodeComment, "en"),
        mk(130, "- Landing page done by Friday\n- Pricing: $49 launch, $69 regular\n- Test the Linux build on Wayland", "okay so landing page done by friday pricing forty nine launch sixty nine regular and test linux on wayland", "Notes", Style::Notes, "en"),
        mk(60 * 26, "Das Meeting ist morgen um 10 Uhr. Bitte bringt die Unterlagen mit.", "ähm das meeting ist morgen um zehn uhr bitte bringt die unterlagen mit", "Mail", Style::Clean, "de"),
    ]
}

pub fn base(ui: &mut Ui) {
    ui.onboarding = None;
    ui.settings = Settings { onboarding_done: true, stt_model: "whisper-turbo".into(), llm_model: "qwen3.5-2b".into(), ..Settings::default() };
    ui.snap = demo_snapshot();
    ui.history = demo_history();
}

pub fn home(ui: &mut Ui) {
    base(ui);
    ui.page = Page::Home;
}
pub fn home_downloading(ui: &mut Ui) {
    base(ui);
    ui.snap.engine.stt = None;
    ui.snap.installed.retain(|m| m != "whisper-turbo");
    ui.snap.downloads.insert("whisper-turbo".into(), DownloadView { done: 241_000_000, total: 574_041_195, error: None });
    ui.snap.last = None;
}
pub fn home_needs_access(ui: &mut Ui) {
    base(ui);
    ui.snap.accessibility = false;
    ui.snap.mic = MicState::Denied;
}
pub fn dictating(ui: &mut Ui) {
    base(ui);
    ui.snap.dictating = true;
}
pub fn history(ui: &mut Ui) {
    base(ui);
    ui.page = Page::History;
}
pub fn history_search(ui: &mut Ui) {
    history(ui);
    ui.history_query = TextEdit::new("thursday");
}
pub fn history_empty(ui: &mut Ui) {
    base(ui);
    ui.page = Page::History;
    ui.history.clear();
}
pub fn history_clear(ui: &mut Ui) {
    history(ui);
    ui.confirm_clear = true;
}
pub fn styles(ui: &mut Ui) {
    base(ui);
    ui.page = Page::Styles;
}
pub fn vocabulary(ui: &mut Ui) {
    base(ui);
    ui.page = Page::Vocabulary;
    ui.settings.vocabulary = vec!["Sayzap".into(), "Kubernetes".into(), "Siobhán".into(), "PostgreSQL".into(), "Rune".into()];
    ui.settings.replacements = vec![
        sayzap_core::settings::Replacement { from: "my email".into(), to: "alex@example.com".into(), case_sensitive: false },
        sayzap_core::settings::Replacement { from: "sign off".into(), to: "Cheers,\nAlex".into(), case_sensitive: false },
    ];
}
pub fn models(ui: &mut Ui) {
    base(ui);
    ui.page = Page::Models;
    ui.snap.downloads.insert("whisper-turbo-q8".into(), DownloadView { done: 312_000_000, total: 874_188_075, error: None });
}
pub fn settings(ui: &mut Ui) {
    base(ui);
    ui.page = Page::Settings;
}
pub fn license_trial(ui: &mut Ui) {
    base(ui);
    ui.page = Page::License;
}
pub fn license_free(ui: &mut Ui) {
    base(ui);
    ui.page = Page::License;
    ui.snap.license = Some(LicenseView::Free { seconds_left: 132 });
}
pub fn license_error(ui: &mut Ui) {
    license_free(ui);
    ui.license_edit = TextEdit::new("SZ1-05D020B95KD800938NKRKAYDXW1H2RKNF5JQ4G35F1GPTW3CCMQ66VVDY4X4PNRJSKBGYX");
    ui.license_message = Some((false, sayzap_license::LicenseError::BadLength.to_string()));
}
pub fn license_licensed(ui: &mut Ui) {
    base(ui);
    ui.page = Page::License;
    ui.snap.license = Some(LicenseView::Licensed { email: "alex@example.com".into(), short_id: "SZ-0123-4567".into(), test: false });
}
pub fn license_transfer(ui: &mut Ui) {
    license_free(ui);
    ui.transfer_key = Some("SZ1-05D020B95KD800938NKRKAYDXW1H2RKNF5JQ4G35F1GPTW3CCMQ66VVDY4X4PNRJSKBGYXVD46EKFAVZGPE3F7AC9380EQV665DFJSDAANN5NEP5677RH8SA1ZY8TV8Q9KDCHV2PZCM64EVSH0Q9GPKJ6KV0038".into());
}
pub fn about(ui: &mut Ui) {
    base(ui);
    ui.page = Page::About;
    ui.snap.update = Some(UpdateView { version: "1.0.1".into(), notes: "Faster partials on Windows.".into(), url: String::new(), paid_upgrade: false });
}

pub fn onboarding(ui: &mut Ui, step: OnboardingStep) {
    base(ui);
    ui.settings.onboarding_done = false;
    ui.onboarding = Some(step);
    ui.snap.license = Some(LicenseView::Trial { days_left: 14 });
}
pub fn ob_welcome(ui: &mut Ui) {
    onboarding(ui, OnboardingStep::Welcome);
}
pub fn ob_mic(ui: &mut Ui) {
    onboarding(ui, OnboardingStep::Microphone);
    ui.snap.mic = MicState::Unknown;
}
pub fn ob_accessibility(ui: &mut Ui) {
    onboarding(ui, OnboardingStep::Accessibility);
    ui.snap.accessibility = false;
}
pub fn ob_hotkey(ui: &mut Ui) {
    onboarding(ui, OnboardingStep::Hotkey);
}
pub fn ob_models(ui: &mut Ui) {
    onboarding(ui, OnboardingStep::Models);
    ui.snap.installed.retain(|m| m == "silero-vad");
    ui.snap.engine.stt = None;
    ui.snap.engine.llm = None;
    ui.snap.downloads.insert("whisper-turbo".into(), DownloadView { done: 401_000_000, total: 574_041_195, error: None });
    ui.snap.downloads.insert("qwen3.5-2b".into(), DownloadView { done: 96_000_000, total: 1_280_835_840, error: None });
}
pub fn ob_try(ui: &mut Ui) {
    onboarding(ui, OnboardingStep::Try);
    ui.try_edit = TextEdit::new("Let's meet on Wednesday.");
}
pub fn ob_done(ui: &mut Ui) {
    onboarding(ui, OnboardingStep::Done);
}

pub const SCENES: &[(&str, fn(&mut Ui))] = &[
    ("home", home),
    ("home-downloading", home_downloading),
    ("home-needs-access", home_needs_access),
    ("dictating", dictating),
    ("history", history),
    ("history-search", history_search),
    ("history-empty", history_empty),
    ("history-clear", history_clear),
    ("styles", styles),
    ("vocabulary", vocabulary),
    ("models", models),
    ("settings", settings),
    ("license-trial", license_trial),
    ("license-free", license_free),
    ("license-error", license_error),
    ("license-licensed", license_licensed),
    ("license-transfer", license_transfer),
    ("about", about),
    ("onboarding-welcome", ob_welcome),
    ("onboarding-microphone", ob_mic),
    ("onboarding-accessibility", ob_accessibility),
    ("onboarding-hotkey", ob_hotkey),
    ("onboarding-models", ob_models),
    ("onboarding-try", ob_try),
    ("onboarding-done", ob_done),
];

/// HUD demo states (`sayzap --hud-preview --snap hud.png --scene listening`).
pub const HUD_SCENES: &[(&str, fn(&mut crate::hud::Hud))] = &[
    ("listening", |h| h.phase = crate::hud::Phase::Listening),
    ("listening-empty", |h| {
        h.phase = crate::hud::Phase::Listening;
        h.partial.clear();
        h.style = None;
    }),
    ("locked", |h| {
        h.phase = crate::hud::Phase::Listening;
        h.locked = true;
        h.style = Some("Email".into());
        h.partial = "Hi Maria, thanks for the notes from yesterday".into();
    }),
    ("limit", |h| {
        h.phase = crate::hud::Phase::Listening;
        h.limit_left = Some(12);
    }),
    ("working", |h| h.phase = crate::hud::Phase::Working("Zapping…".into())),
    ("polishing", |h| h.phase = crate::hud::Phase::Working("Polishing…".into())),
    ("done", |h| h.phase = crate::hud::Phase::Done("23 words".into())),
    ("clipboard", |h| h.phase = crate::hud::Phase::Done("Copied — press ⌘V to paste".into())),
    ("error", |h| h.phase = crate::hud::Phase::Error("Today's 5 free minutes are used up. Buy Sayzap to keep talking.".into())),
];
