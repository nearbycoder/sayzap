//! Styles: how dictated text is cleaned up or rewritten, by default and per app.

use rune::{El, col, el, row, text};
use sayzap_core::styles::{AppRule, Style};

use super::brand::*;
use crate::state::Ui;

pub const STYLE_LABELS: [&str; 6] = ["Clean", "Email", "Chat message", "Notes", "Code comment", "Verbatim"];

pub fn style_from_label(label: &str) -> Style {
    Style::ALL.into_iter().find(|s| s.label() == label).unwrap_or(Style::Clean)
}

fn style_card(ui: &Ui, p: &Paint, style: Style) -> El {
    let selected = ui.settings.default_style == style;
    let tint = style_tint(p, style);
    let mode_tag = if !style.uses_llm() {
        "INSTANT"
    } else if ui.settings.ai_cleanup {
        "AI"
    } else {
        "RULES"
    };
    col()
        .key(format!("style-{}", style.id()))
        .role("radio")
        .label(style.label())
        .description(style.blurb())
        .checked(selected)
        .focusable(true)
        .focus_selected(selected)
        .press_on_return()
        .w_full()
        .min_w(0.0)
        .min_h(108.0)
        .gap(8.0)
        .padding(14.0)
        .radius(14.0)
        .fill(if selected { tint.alpha(if p.dark { 0.16 } else { 0.08 }) } else { p.t.card })
        .border(if selected { 1.5 } else { p.hair }, if selected { tint } else { p.t.card_border })
        .hover(p.t.hover)
        .cursor(rune::Cursor::Pointer)
        .on_press(move |ui: &mut Ui| ui.change(|s| s.default_style = style))
        .child(
            row().key("style-head").w_full().gap(8.0).center_y()
                .child(el().key("swatch").size(10.0, 10.0).radius(5.0).fill(tint).a11y_hidden())
                .child(text(style.label()).key("style-name").grow(1.0).shrink().min_w(0.0).truncate().font(H2).color(p.t.text).a11y_hidden())
                .child(
                    el().key("style-mode")
                        .h(18.0)
                        .px(6.0)
                        .center()
                        .radius(5.0)
                        .fill(if selected { tint.alpha(if p.dark { 0.24 } else { 0.16 }) } else { p.surface_inset })
                        .child(text(if selected { "ACTIVE" } else { mode_tag }).font(MICRO_MONO).color(if selected { tint } else { p.muted() }).a11y_hidden()),
                ),
        )
        .child(text(style.blurb()).key("style-blurb").w_full().wrap().font(SMALL).color(p.muted()).a11y_hidden())
}

pub fn view(ui: &Ui, p: &Paint, overlays: &mut Vec<El>) -> El {
    let grid = rune::memo("style-grid", (p.dark, p.hair.to_bits(), ui.settings.default_style, ui.settings.ai_cleanup), || {
        let mut grid = col().key("style-grid").role("radiogroup").label("Default style").focus_group().w_full().auto_fit_columns(185.0).gap(10.0);
        for style in Style::ALL {
            grid = grid.child(style_card(ui, p, style));
        }
        grid
    });
    let llm_status = match (&ui.snap.engine.llm, ui.settings.ai_cleanup) {
        (_, false) => "Off: only the quick rules run (fillers, spacing, capitals).".to_string(),
        (Some(id), true) => format!("On: {} runs on this computer.", sayzap_core::models::get(id).map(|m| m.name).unwrap_or(id)),
        (None, true) if ui.snap.is_installed(&ui.settings.llm_model) => "On: loading the cleanup model…".to_string(),
        (None, true) => "On, but the cleanup model isn't downloaded yet (Models page).".to_string(),
    };
    let ai = section(p, "ai-section", "Cleanup", vec![
        toggle_row(p, "ai-toggle", "AI cleanup and rewrites", Some(&llm_status), ui.settings.ai_cleanup, |ui: &mut Ui| ui.change(|s| s.ai_cleanup = !s.ai_cleanup)),
        toggle_row(p, "tidy-toggle", "Remove filler words", Some("“um”, “uh” and stutters, instantly, even without AI."), ui.settings.tidy, |ui: &mut Ui| ui.change(|s| s.tidy = !s.tidy)),
    ]);

    // Per-app rules
    let mut rules: Vec<El> = Vec::new();
    for (i, rule) in ui.settings.app_rules.iter().enumerate() {
        let key = format!("rule-style-{i}");
        let toggle_key = key.clone();
        let select = rune_kit::Select::new(key.clone(), &STYLE_LABELS)
            .label(format!("Style for {}", rule.matcher))
            .current(Some(rule.style.label()))
            .width(150.0)
            .open(ui.popup_is(&key))
            .on_toggle(move |ui: &mut Ui| ui.toggle_popup(&toggle_key))
            .on_close(|ui: &mut Ui| ui.popup = None)
            .on_choose(move |ui: &mut Ui, v: &str, _| {
                let st = style_from_label(v);
                ui.popup = None;
                ui.change(|s| {
                    if let Some(r) = s.app_rules.get_mut(i) {
                        r.style = st;
                    }
                });
            })
            .build(&p.k, overlays);
        let tint = style_tint(p, rule.style);
        let matcher_chip = el()
            .key("rule-app")
            .h(22.0)
            .px(9.0)
            .max_w(240.0)
            .shrink()
            .min_w(0.0)
            .center()
            .radius(11.0)
            .fill(tint.alpha(if p.dark { 0.18 } else { 0.11 }))
            .border(p.hair, tint.alpha(if p.dark { 0.30 } else { 0.22 }))
            .child(
                text(rule.matcher.clone())
                    .key("chip-label")
                    .shrink()
                    .min_w(0.0)
                    .truncate()
                    .font(LABEL)
                    .color(if p.dark { tint.mix(rune::Color::WHITE, 0.32) } else { tint.mix(rune::Color::BLACK, 0.22) }),
            );
        rules.push(
            row().key(format!("rule-{}-{}", i, rule.matcher)).w_full().min_h(48.0).px(12.0).gap(10.0).center_y()
                .child(text("When dictating into").key("rule-when").font(SMALL).color(p.muted()))
                .child(matcher_chip)
                .child(spacer())
                .child(select)
                .child(
                    rune_kit::IconButton::new(&I_TRASH)
                        .label(format!("Remove rule for {}", rule.matcher))
                        .on_press(move |ui: &mut Ui| {
                            ui.change(|s| {
                                if i < s.app_rules.len() {
                                    s.app_rules.remove(i);
                                }
                            })
                        })
                        .build(&p.k)
                        .key("rule-remove"),
                ),
        );
    }
    let add_key = "rule-new-style";
    let add_row = row().key("rule-add").w_full().px(12.0).py(10.0).gap(10.0).center_y()
        .child(
            rune_kit::TextInput::new(&ui.rule_app)
                .label("App name")
                .placeholder("App name, e.g. notion")
                .width(None)
                .on_edit(|ui: &mut Ui| &mut ui.rule_app)
                .on_submit(|ui: &mut Ui, _| add_rule(ui))
                .build(&p.k)
                .key("rule-app-input")
                .grow(1.0),
        )
        .child(
            rune_kit::Select::new(add_key, &STYLE_LABELS)
                .label("Style for the new rule")
                .current(Some(ui.rule_style.label()))
                .width(150.0)
                .open(ui.popup_is(add_key))
                .on_toggle(move |ui: &mut Ui| ui.toggle_popup(add_key))
                .on_close(|ui: &mut Ui| ui.popup = None)
                .on_choose(|ui: &mut Ui, v: &str, _| {
                    ui.rule_style = style_from_label(v);
                    ui.popup = None;
                })
                .build(&p.k, overlays),
        )
        .child(button(p, "rule-add-button", "Add rule", false, |ui: &mut Ui, _| add_rule(ui)));
    rules.push(add_row);
    let rules = section(p, "rules-section", "Per-app styles", rules);

    let body = col().key("styles").w_full().gap(18.0)
        .child(col().key("default-style").w_full().gap(8.0)
            .child(text("Default style").key("default-title").role("heading").level(2).font(H2).color(p.t.text))
            .child(grid))
        .child(ai)
        .child(rules);
    page(p, "page-styles", "Styles", "Choose how your words are polished. Apps you list below get their own style automatically.", body)
}

fn add_rule(ui: &mut Ui) {
    let m = ui.rule_app.text.trim().to_string();
    if m.is_empty() {
        return;
    }
    let style = ui.rule_style;
    ui.rule_app.clear();
    let lower = m.to_lowercase();
    ui.change(|s| {
        s.app_rules.retain(|r| r.matcher.to_lowercase() != lower);
        s.app_rules.insert(0, AppRule::new(&m, style));
    });
}
