//! Home: how to dictate, whether Sayzap is ready, a box to try it, and today's numbers.

use rune::{Color, El, col, el, icon, row, text};
use sayzap_core::history::Stats;
use sayzap_platform::HotkeySpec;

use super::brand::*;
use crate::state::{Cmd, MicState, Page, Ui};

pub fn hotkey_label(spec: &str) -> String {
    HotkeySpec::parse(spec).map(|h| h.to_string()).unwrap_or_else(|_| spec.to_string())
}

pub fn view(ui: &Ui, p: &Paint, _overlays: &mut Vec<El>) -> El {
    let s = &ui.snap;
    let ptt = hotkey_label(&ui.settings.ptt_hotkey);
    let toggle = hotkey_label(&ui.settings.toggle_hotkey);

    let hero = col()
        .key("hero")
        .w_full()
        .padding(24.0)
        .gap(16.0)
        .radius(20.0)
        .fill(p.t.card)
        .border(p.hair, p.t.card_border)
        .shadow(2.0, 10.0, p.t.shadow)
        .child(
            row().key("hero-line").gap(12.0).center_y().flex_wrap()
                .child(text("Hold").key("hold-word").font(H1).color(p.t.text))
                .child(keycap(p, "ptt-cap", &ptt, true))
                .child(text("and talk.").key("talk-word").font(H1).color(p.t.text)),
        )
        .child(
            text(format!(
                "Let go and your words land wherever your cursor is. Double-tap {ptt} to dictate hands-free, or press {toggle} to start and stop."
            ))
            .key("hero-help")
            .wrap()
            .font(BODY)
            .color(p.muted()),
        )
        .child(
            row().key("hero-actions").gap(10.0).center_y()
                .child(cta(p, "start-dictation", if s.dictating { "Stop dictation" } else { "Start dictation" }, |ui: &mut Ui, _| ui.send(Cmd::ToggleDictation)))
                .child(button(p, "change-keys", "Change keys", false, |ui: &mut Ui, _| ui.page = Page::Settings)),
        );

    let mut notes: Vec<El> = Vec::new();
    if s.mic == MicState::Denied {
        notes.push(row().key("mic-note-row").w_full().gap(10.0).center_y()
            .child(note(p, "mic-note", "Sayzap can't hear you: microphone access is off.", p.tangerine))
            .child(button(p, "fix-mic", "Allow", false, |ui: &mut Ui, _| ui.send(Cmd::OpenPrivacy("microphone")))));
    }
    if !s.accessibility {
        notes.push(row().key("ax-note-row").w_full().gap(10.0).center_y()
            .child(note(p, "ax-note", "To type into other apps and hear the hold-to-talk key, turn on Sayzap in Accessibility settings.", p.tangerine))
            .child(button(p, "fix-ax", "Open", false, |ui: &mut Ui, _| ui.send(Cmd::RequestAccessibility))));
    }
    if let Some(e) = &s.hotkey_error {
        notes.push(note(p, "hotkey-note", e, p.tangerine));
    }
    let stt_ready = s.engine.stt.is_some();
    if !stt_ready && s.downloads.is_empty() && s.engine.loading.is_empty() && !ui.settings.stt_model.is_empty() && !s.is_installed(&ui.settings.stt_model) {
        notes.push(row().key("model-note-row").w_full().gap(10.0).center_y()
            .child(note(p, "model-note", "The speech model isn't downloaded yet.", p.volt))
            .child(button(p, "goto-models", "Get it", false, |ui: &mut Ui, _| ui.page = Page::Models)));
    }
    for (id, d) in &s.downloads {
        let name = sayzap_core::models::get(id).map(|m| m.name).unwrap_or("Model");
        let frac = if d.total > 0 { d.done as f32 / d.total as f32 } else { 0.0 };
        notes.push(
            col().key(format!("dl-{id}")).w_full().gap(6.0)
                .child(row().key("dl-head").justify_between()
                    .child(text(format!("Downloading {name}")).key("dl-name").font(LABEL).color(p.t.text))
                    .child(text(format!("{} of {}", mb(d.done), mb(d.total))).key("dl-size").font(MONO).color(p.muted())))
                .child(bar(p, "dl-bar", frac, p.volt)),
        );
    }

    let try_box = col()
        .key("try")
        .w_full()
        .gap(8.0)
        .child(text("Try it here").key("try-title").role("heading").level(2).font(H2).color(p.t.text))
        .child(
            rune_kit::TextArea::new(&ui.try_edit)
                .label("Practice area")
                .placeholder(format!("Click here, hold {ptt} and say something like “Hey Sam, the deck is ready, no wait, it's almost ready.”"))
                .on_edit(|ui: &mut Ui| &mut ui.try_edit)
                .build(&p.k)
                .key("try-area")
                .w_full()
                .min_h(96.0),
        );

    let stats = stats_row(p, &s.stats);

    let last = s.last.as_ref().map(|l| {
        col().key("last").w_full().gap(8.0).padding(16.0).radius(14.0).fill(p.t.card).border(p.hair, p.t.card_border)
            .child(row().key("last-head").gap(8.0).center_y()
                .child(text("Last dictation").key("last-title").font(LABEL).color(p.muted()))
                .children(l.app.as_ref().map(|a| chip(p, "last-app", a, p.volt)))
                .child(chip(p, "last-style", l.style.label(), p.pop))
                .child(spacer())
                .child(text(format!("{} ms", l.ms)).key("last-ms").font(MONO).color(p.muted())))
            .child(text(l.text.clone()).key("last-text").wrap().max_lines(4).font(BODY).color(p.t.text))
            .child(row().key("last-actions").gap(8.0)
                .child(button(p, "last-copy", "Copy", false, {
                    let t = l.text.clone();
                    move |ui: &mut Ui, _| ui.send(Cmd::Copy(t.clone()))
                }))
                .children((!l.inserted).then(|| text("Left on the clipboard — paste with ⌘V / Ctrl+V").key("last-clip").font(SMALL).color(p.tangerine))))
    });

    let body = col()
        .key("home")
        .w_full()
        .gap(18.0)
        .child(hero)
        .children(notes)
        .child(stats)
        .children(last)
        .child(try_box);
    page(p, "page-home", "Home", "", body)
}

fn stats_row(p: &Paint, s: &Stats) -> El {
    let tile = |key: &'static str, value: String, label: &'static str, tint: Color| {
        col().key(key).grow(1.0).min_w(0.0).gap(4.0).padding(16.0).radius(14.0).fill(p.t.card).border(p.hair, p.t.card_border)
            .role("group").label(format!("{label}: {value}"))
            .child(text(value).key("stat-value").font(STAT).color(tint).a11y_hidden())
            .child(text(label).key("stat-label").font(SMALL).color(p.muted()).a11y_hidden())
    };
    row().key("stats").w_full().gap(12.0)
        .child(tile("stat-today", thousands(s.words_today), "words today", p.volt))
        .child(tile("stat-total", thousands(s.total_words), "words all time", p.pop))
        .child(tile("stat-saved", minutes(s.minutes_saved()), "saved vs. typing", p.mint))
        .child(tile("stat-count", thousands(s.dictations), "dictations", if p.dark { p.zap } else { Color::BLACK.mix(p.zap, 0.55) }))
}

#[allow(dead_code)]
fn mic_icon(p: &Paint) -> El {
    el().size(16.0, 16.0).child(icon(&I_MIC, 16.0).color(p.muted()))
}
