//! Vocabulary: words Sayzap should spell your way, and text replacements.

use rune::{El, col, el, icon, row, text};
use sayzap_core::settings::Replacement;

use super::brand::*;
use crate::state::Ui;

pub fn view(ui: &Ui, p: &Paint, _overlays: &mut Vec<El>) -> El {
    // Words (memoized so typing in the inputs below doesn't rebuild every chip)
    let chips = rune::memo("vocab-chips", (p.dark, p.hair.to_bits(), &ui.settings.vocabulary), || {
        let mut chips = row().key("vocab-chips").role("list").label("Custom words").w_full().gap(8.0).flex_wrap();
        for (i, w) in ui.settings.vocabulary.iter().enumerate() {
            let word = w.clone();
            chips = chips.child(
                row()
                    .key(format!("word-{i}"))
                    .role("listitem")
                    .label(w.clone())
                    .h(30.0)
                    .pl(12.0)
                    .pr(5.0)
                    .gap(6.0)
                    .center_y()
                    .radius(15.0)
                    .fill(p.volt.alpha(if p.dark { 0.18 } else { 0.10 }))
                    .border(p.hair, p.volt.alpha(if p.dark { 0.30 } else { 0.22 }))
                    .child(text(w.clone()).key("word-text").font(LABEL).color(p.t.text).a11y_hidden())
                    .child(
                        el().key("word-remove")
                            .role("button")
                            .label(format!("Remove {w}"))
                            .focusable(true)
                            .press_on_return()
                            .size(20.0, 20.0)
                            .radius(10.0)
                            .center()
                            .hover(p.volt.alpha(0.22))
                            .cursor(rune::Cursor::Pointer)
                            .on_press(move |ui: &mut Ui| {
                                let word = word.clone();
                                ui.change(|s| s.vocabulary.retain(|v| *v != word));
                            })
                            .child(icon(&I_X, 11.0).color(p.muted()).a11y_hidden()),
                    ),
            );
        }
        if ui.settings.vocabulary.is_empty() {
            chips = chips.child(text("No custom words yet. Add names, products and jargon you use.").key("vocab-empty").font(SMALL).color(p.muted()));
        }
        chips
    });
    let words = col().key("words").w_full().gap(12.0).padding(16.0).radius(14.0).fill(p.t.card).border(p.hair, p.t.card_border)
        .child(chips)
        .child(
            row().key("word-add").w_full().gap(10.0).center_y()
                .child(
                    rune_kit::TextInput::new(&ui.vocab_edit)
                        .label("New word")
                        .placeholder("e.g. Kubernetes, Siobhán, Sayzap")
                        .width(None)
                        .on_edit(|ui: &mut Ui| &mut ui.vocab_edit)
                        .on_submit(|ui: &mut Ui, _| add_word(ui))
                        .build(&p.k)
                        .key("word-input")
                        .grow(1.0),
                )
                .child(button(p, "word-add-button", "Add", false, |ui: &mut Ui, _| add_word(ui))),
        );

    // Replacements (memoized per row so typing in the add-replacement inputs skips rebuilding existing rows)
    let mut reps: Vec<El> = Vec::new();
    for (i, r) in ui.settings.replacements.iter().enumerate() {
        let row_key = format!("rep-{i}");
        let row_el = rune::memo(row_key.clone(), (p.dark, p.hair.to_bits(), r.from.as_str(), r.to.as_str(), r.case_sensitive), || {
            row().key(row_key).w_full().min_h(48.0).px(12.0).py(8.0).gap(10.0).center_y()
                .child(text(format!("“{}”", r.from)).key("rep-from").max_w(240.0).shrink().min_w(0.0).truncate().font(BODY).color(p.t.text))
                .child(text("→").key("rep-arrow").font(BODY).color(p.muted()).a11y_hidden())
                .child(
                    el().key("rep-to-pill")
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .px(9.0)
                        .py(5.0)
                        .radius(7.0)
                        .fill(p.surface_inset)
                        .child(text(r.to.clone()).key("rep-to").w_full().min_w(0.0).wrap().font(MONO).color(p.volt)),
                )
                .child(
                    rune_kit::IconButton::new(&I_TRASH)
                        .label(format!("Remove replacement for {}", r.from))
                        .on_press(move |ui: &mut Ui| {
                            ui.change(|s| {
                                if i < s.replacements.len() {
                                    s.replacements.remove(i);
                                }
                            })
                        })
                        .build(&p.k)
                        .key("rep-remove"),
                )
        });
        reps.push(row_el);
    }
    reps.push(
        row().key("rep-add").w_full().px(12.0).py(10.0).gap(10.0).center_y()
            .child(
                rune_kit::TextInput::new(&ui.rep_from)
                    .label("When I say")
                    .placeholder("When I say… (e.g. my address)")
                    .width(None)
                    .on_edit(|ui: &mut Ui| &mut ui.rep_from)
                    .on_submit(|ui: &mut Ui, _| add_replacement(ui))
                    .build(&p.k)
                    .key("rep-from-input")
                    .grow(1.0),
            )
            .child(
                rune_kit::TextInput::new(&ui.rep_to)
                    .label("Type")
                    .placeholder("…type this")
                    .width(None)
                    .on_edit(|ui: &mut Ui| &mut ui.rep_to)
                    .on_submit(|ui: &mut Ui, _| add_replacement(ui))
                    .build(&p.k)
                    .key("rep-to-input")
                    .grow(1.0),
            )
            .child(button(p, "rep-add-button", "Add", false, |ui: &mut Ui, _| add_replacement(ui))),
    );

    let commands = section(p, "commands-section", "Spoken commands", vec![toggle_row(
        p,
        "commands-toggle",
        "“New line” and “new paragraph”",
        Some("Say them to break lines (English)."),
        ui.settings.spoken_commands,
        |ui: &mut Ui| ui.change(|s| s.spoken_commands = !s.spoken_commands),
    )]);

    let body = col().key("vocab").w_full().gap(18.0)
        .child(col().key("words-block").gap(8.0)
            .child(text("Custom words").key("words-title").role("heading").level(2).font(H2).color(p.t.text))
            .child(text("Sayzap listens for these and spells them exactly like this.").key("words-help").font(SMALL).color(p.muted()))
            .child(words))
        .child(col().key("reps-block").gap(8.0)
            .child(text("Replacements").key("reps-title").role("heading").level(2).font(H2).color(p.t.text))
            .child(text("Say a phrase, get your text: signatures, addresses, links.").key("reps-help").font(SMALL).color(p.muted()))
            .child(section(p, "reps-section", "", reps)))
        .child(commands);
    page(p, "page-vocabulary", "Vocabulary", "Teach Sayzap your words.", body)
}

fn add_word(ui: &mut Ui) {
    let w = ui.vocab_edit.text.trim().to_string();
    if w.is_empty() {
        return;
    }
    ui.vocab_edit.clear();
    let lower = w.to_lowercase();
    ui.change(|s| {
        if !s.vocabulary.iter().any(|v| v.to_lowercase() == lower) {
            s.vocabulary.push(w);
        }
    });
}

fn add_replacement(ui: &mut Ui) {
    let from = ui.rep_from.text.trim().to_string();
    let to = ui.rep_to.text.trim().to_string();
    if from.is_empty() || to.is_empty() {
        return;
    }
    ui.rep_from.clear();
    ui.rep_to.clear();
    let lower = from.to_lowercase();
    ui.change(|s| {
        if let Some(existing) = s.replacements.iter_mut().find(|r| r.from.to_lowercase() == lower) {
            existing.from = from;
            existing.to = to;
        } else {
            s.replacements.push(Replacement { from, to, case_sensitive: false });
        }
    });
}
