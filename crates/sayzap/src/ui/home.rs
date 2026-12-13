//! Home: how to dictate, whether Sayzap is ready, a box to try it, and today's numbers.

use std::cell::RefCell;
use std::collections::HashMap;

use rune::{Color, El, col, el, row, text};
use sayzap_core::history::Stats;
use sayzap_platform::HotkeySpec;

use super::brand::*;
use crate::state::{Cmd, MicState, Page, Ui};

/// Cached hotkey formatting so repeated Home/Onboarding/Tray renders avoid reparsing `HotkeySpec`
/// every frame.
pub fn hotkey_label(spec: &str) -> String {
    if spec.is_empty() {
        return String::new();
    }
    thread_local! {
        static CACHE: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
    }
    CACHE.with(|c| {
        let mut map = c.borrow_mut();
        if let Some(cached) = map.get(spec) {
            return cached.clone();
        }
        let formatted = HotkeySpec::parse(spec).map(|h| h.to_string()).unwrap_or_else(|_| spec.to_string());
        if map.len() < 32 {
            map.insert(spec.to_string(), formatted.clone());
        }
        formatted
    })
}

fn hero_hint(ptt: &str, toggle: &str, double_tap_lock: bool) -> String {
    match (double_tap_lock, !toggle.is_empty()) {
        (true, true) => format!("Let go and your words land wherever your cursor is. Double-tap {ptt} for hands-free, or press {toggle} to toggle."),
        (true, false) => format!("Let go and your words land wherever your cursor is. Double-tap {ptt} for hands-free."),
        (false, true) => format!("Let go and your words land wherever your cursor is. Or press {toggle} to toggle."),
        (false, false) => "Let go and your words land wherever your cursor is.".into(),
    }
}

pub fn view(ui: &Ui, p: &Paint, _overlays: &mut Vec<El>) -> El {
    let s = &ui.snap;
    let ptt = hotkey_label(&ui.settings.ptt_hotkey);
    let toggle = hotkey_label(&ui.settings.toggle_hotkey);

    let hero_inner = col()
        .key("hero-inner")
        .w_full()
        .px(24.0)
        .pt(20.0)
        .pb(22.0)
        .gap(14.0)
        .child(
            row().key("hero-eyebrow").gap(8.0).center_y()
                .child(
                    el().key("hero-dot")
                        .size(7.0, 7.0)
                        .radius(3.5)
                        .fill(if s.dictating { p.pop } else { p.mint })
                        .a11y_hidden(),
                )
                .child(
                    text(if s.dictating { "LIVE DICTATION ACTIVE" } else { "HOLD TO TALK · ON-DEVICE" })
                        .key("hero-tag")
                        .font(MICRO_MONO)
                        .color(if s.dictating { p.pop } else { p.muted() }),
                ),
        )
        .child(
            row().key("hero-line").gap(12.0).center_y().flex_wrap()
                .child(text("Hold").key("hold-word").font(H1).color(p.t.text))
                .child(keycap(p, "ptt-cap", &ptt, true))
                .child(text("and talk.").key("talk-word").font(H1).color(p.t.text)),
        )
        .child(
            text(hero_hint(&ptt, &toggle, ui.settings.double_tap_lock))
                .key("hero-help")
                .wrap()
                .font(BODY)
                .color(p.muted()),
        )
        .child(
            row().key("hero-actions").gap(10.0).pt(2.0).center_y()
                .child(cta(p, "start-dictation", if s.dictating { "Stop dictation" } else { "Start dictation" }, |ui: &mut Ui, _| ui.send(Cmd::ToggleDictation)))
                .child(button(p, "change-keys", "Change keys", false, |ui: &mut Ui, _| ui.page = Page::Settings)),
        );

    let hero = col()
        .key("hero")
        .w_full()
        .radius(18.0)
        .clip_rounded(18.0)
        .fill(p.t.card)
        .border(if s.dictating { 1.5 } else { p.hair }, if s.dictating { p.pop.alpha(0.65) } else { p.t.card_border })
        .shadow(4.0, 18.0, if p.dark { Color::BLACK.alpha(0.35) } else { BRAND.light_volt.alpha(0.08) })
        .child(spectrum_bar("hero-spectrum", 3.5))
        .child(hero_inner);

    let mut notes: Vec<El> = Vec::new();
    if s.mic == MicState::Denied {
        notes.push(note_with(p, "mic-note", "Sayzap can't hear you: microphone access is off.", p.tangerine,
            Some(button(p, "fix-mic", "Allow", false, |ui: &mut Ui, _| ui.send(Cmd::OpenPrivacy("microphone"))))));
    }
    if !s.accessibility {
        notes.push(note_with(p, "ax-note", "To type into other apps and hear the hold-to-talk key, turn on Sayzap in Accessibility settings.", p.tangerine,
            Some(button(p, "fix-ax", "Open", false, |ui: &mut Ui, _| ui.send(Cmd::RequestAccessibility)))));
    }
    if let Some(e) = &s.hotkey_error {
        notes.push(note(p, "hotkey-note", e, p.tangerine));
    }
    if let Some(e) = &ui.toggle_hotkey_error {
        notes.push(note(p, "toggle-hotkey-note", e, p.tangerine));
    }
    let stt_ready = s.engine.stt.is_some();
    if !stt_ready && s.downloads.is_empty() && s.engine.loading.is_empty() && !ui.settings.stt_model.is_empty() && !s.is_installed(&ui.settings.stt_model) {
        notes.push(note_with(p, "model-note", "The speech model isn't downloaded yet.", p.volt,
            Some(button(p, "goto-models", "Get it", false, |ui: &mut Ui, _| ui.page = Page::Models))));
    }
    for (id, d) in &s.downloads {
        let name = sayzap_core::models::get(id).map(|m| m.name).unwrap_or("Model");
        if let Some(err) = &d.error {
            let retry_id = id.clone();
            notes.push(note_with(
                p,
                &format!("dl-err-{id}"),
                &format!("Couldn't download {name}: {err}"),
                p.tangerine,
                Some(button(p, &format!("dl-retry-{id}"), "Retry", false, move |ui: &mut Ui, _| {
                    ui.send(Cmd::Download(retry_id.clone()))
                })),
            ));
        } else {
            let frac = if d.total > 0 { d.done as f32 / d.total as f32 } else { 0.0 };
            notes.push(
                col().key(format!("dl-{id}")).w_full().gap(8.0).padding(14.0).radius(14.0).fill(p.t.card).border(p.hair, p.t.card_border)
                    .child(row().key("dl-head").justify_between().center_y()
                        .child(text(format!("Downloading {name}")).key("dl-name").font(LABEL).color(p.t.text))
                        .child(text(format!("{} of {}", mb(d.done), mb(d.total))).key("dl-size").font(MONO).color(p.muted())))
                    .child(bar(p, "dl-bar", frac, p.volt)),
            );
        }
    }

    let stats = stats_row(p, &s.stats);

    let last = s.last.as_ref().map(|l| {
        col().key("last").w_full().gap(10.0).padding(16.0).radius(14.0).fill(p.t.card).border(p.hair, p.t.card_border)
            .child(
                row().key("last-head").gap(8.0).center_y().flex_wrap()
                    .child(text("LAST DICTATION").key("last-title").font(MICRO_MONO).color(p.muted()))
                    .children(l.app.as_ref().map(|a| chip(p, "last-app", a, p.volt)))
                    .child(chip(p, "last-style", l.style.label(), style_tint(p, l.style)))
                    .child(spacer())
                    .child(
                        el().key("last-ms-pill").h(22.0).px(8.0).center().radius(6.0).fill(p.surface_inset)
                            .child(text(format!("{} ms", l.ms)).key("last-ms").font(MONO).color(p.muted())),
                    ),
            )
            .child(text(l.text.clone()).key("last-text").wrap().max_lines(4).font(BODY).color(p.t.text))
            .child(
                row().key("last-actions").gap(10.0).center_y()
                    .child(button(p, "last-copy", "Copy", false, |ui: &mut Ui, _| {
                        if let Some(last) = &ui.snap.last {
                            let t = last.text.clone();
                            ui.send(Cmd::Copy(t));
                        }
                    }))
                    .children((!l.inserted).then(|| text("Left on the clipboard — paste with ⌘V / Ctrl+V").key("last-clip").font(SMALL).color(p.tangerine))),
            )
    });

    let try_box = col()
        .key("try")
        .w_full()
        .gap(8.0)
        .child(
            row().key("try-head").justify_between().center_y()
                .child(text("Try it here").key("try-title").role("heading").level(2).font(H2).color(p.t.text))
                .child(text("Practice sandbox").key("try-sub").font(MICRO_MONO).color(p.muted())),
        )
        .child(
            rune_kit::TextArea::new(&ui.try_edit)
                .label("Practice area")
                .placeholder(format!("Click here, hold {ptt} and say something like “Hey Sam, the deck is ready, no wait, it's almost ready.”"))
                .on_edit(|ui: &mut Ui| &mut ui.try_edit)
                .build(&p.k)
                .key("try-area")
                .w_full()
                .min_h(88.0),
        );

    let body = col()
        .key("home")
        .w_full()
        .gap(16.0)
        .child(hero)
        .children(notes)
        .child(stats)
        .children(last)
        .child(try_box);
    page(p, "page-home", "Home", "", body)
}

fn stats_row(p: &Paint, s: &Stats) -> El {
    let tile = |key: &'static str, value: String, label: &'static str, tint: Color| {
        col().key(key)
            .grow(1.0)
            .min_w(0.0)
            .gap(6.0)
            .padding(14.0)
            .radius(14.0)
            .fill(p.t.card)
            .border(p.hair, p.t.card_border)
            .role("group")
            .label(format!("{label}: {value}"))
            .child(el().key("stat-bar").w(24.0).h(3.0).radius(1.5).fill(tint).a11y_hidden())
            .child(text(value).key("stat-value").font(STAT).color(p.t.text).a11y_hidden())
            .child(text(label).key("stat-label").font(SMALL).color(p.muted()).a11y_hidden())
    };
    row().key("stats").w_full().gap(10.0)
        .child(tile("stat-today", thousands(s.words_today), "words today", p.volt))
        .child(tile("stat-total", thousands(s.total_words), "words all time", p.pop))
        .child(tile("stat-saved", minutes(s.minutes_saved()), "saved vs. typing", p.mint))
        .child(tile("stat-count", thousands(s.dictations), "dictations", p.zap_ink()))
}
