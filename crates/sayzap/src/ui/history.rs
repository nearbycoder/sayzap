//! History: every dictation, searchable, kept only on this computer.

use chrono::{DateTime, Local, NaiveDate, Utc};
use rune::{El, col, el, icon, row, text};

use super::brand::*;
use crate::state::{Cmd, Ui};

const MAX_SHOWN: usize = 300;

fn when(at: &DateTime<Utc>, today: NaiveDate, yesterday: Option<NaiveDate>) -> String {
    let local = at.with_timezone(&Local);
    let date = local.date_naive();
    if date == today {
        local.format("Today %H:%M").to_string()
    } else if Some(date) == yesterday {
        local.format("Yesterday %H:%M").to_string()
    } else {
        local.format("%b %-d, %H:%M").to_string()
    }
}

/// Entries matching the search box (newest first).
pub fn visible(ui: &Ui) -> Vec<&sayzap_core::history::Entry> {
    let q = ui.history_query.text.trim();
    if q.is_empty() {
        return ui.history.iter().take(MAX_SHOWN).collect();
    }
    let terms: Vec<String> = q.split_whitespace().map(|t| t.to_lowercase()).collect();
    let all_ascii = terms.iter().all(|t| t.is_ascii());
    ui.history
        .iter()
        .filter(|e| {
            let app = e.app.as_deref().unwrap_or("");
            let raw_differs = e.raw != e.text;
            if all_ascii {
                return terms.iter().all(|t| {
                    sayzap_core::contains_ignore_case_any(&e.text, t)
                        || (raw_differs && sayzap_core::contains_ignore_case_any(&e.raw, t))
                        || sayzap_core::contains_ignore_case_any(app, t)
                });
            }
            let text_lc = e.text.to_lowercase();
            let raw_lc = raw_differs.then(|| e.raw.to_lowercase());
            let app_lc = (!app.is_empty()).then(|| app.to_lowercase());
            terms.iter().all(|t| {
                text_lc.contains(t.as_str())
                    || raw_lc.as_deref().is_some_and(|r| r.contains(t.as_str()))
                    || app_lc.as_deref().is_some_and(|a| a.contains(t.as_str()))
            })
        })
        .take(MAX_SHOWN)
        .collect()
}

pub fn view(ui: &Ui, p: &Paint, overlays: &mut Vec<El>) -> El {
    let entries = visible(ui);
    let total = ui.history.len();
    let shown = entries.len();
    let query_empty = ui.history_query.text.trim().is_empty();
    let count_label = if query_empty {
        if shown < total {
            format!("Showing {shown} of {total}")
        } else {
            format!("{total} dictation{}", if total == 1 { "" } else { "s" })
        }
    } else if shown == MAX_SHOWN {
        format!("{shown}+ of {total}")
    } else {
        format!("{shown} of {total}")
    };

    let clear_btn = rune_kit::Button::new("Clear all")
        .variant(rune_kit::ButtonVariant::Neutral)
        .disabled(ui.history.is_empty())
        .on_press(|ui: &mut Ui| ui.confirm_clear = true)
        .build(&p.k)
        .key("history-clear");

    let search = row()
        .key("history-tools")
        .w_full()
        .gap(10.0)
        .center_y()
        .child(
            rune_kit::TextInput::new(&ui.history_query)
                .label("Search history")
                .placeholder("Search everything you've said…")
                .width(None)
                .on_edit(|ui: &mut Ui| &mut ui.history_query)
                .build(&p.k)
                .key("history-search")
                .grow(1.0),
        )
        .children((total > 0).then(|| {
            el().key("history-count-pill").h(26.0).px(9.0).center().radius(7.0).fill(p.surface_inset)
                .child(text(count_label).key("history-count").font(MONO).color(p.muted()))
        }))
        .child(clear_btn);

    let list: El = if ui.history.is_empty() {
        col().key("history-empty").w_full().padding(36.0).gap(10.0).center().radius(16.0).fill(p.t.card).border(p.hair, p.t.card_border)
            .child(el().size(48.0, 48.0).radius(14.0).center().fill(p.volt.alpha(if p.dark { 0.16 } else { 0.09 })).child(icon(&I_HISTORY, 22.0).color(p.volt)).a11y_hidden())
            .child(text("Nothing here yet").key("empty-title").font(H2).color(p.t.text))
            .child(text(if ui.settings.history_enabled {
                "Your dictations will show up here. Everything stays on this computer."
            } else {
                "History is turned off in Settings."
            }).key("empty-body").wrap().align(rune::Align::Center).font(BODY).color(p.muted()))
    } else if entries.is_empty() {
        col().key("history-nomatch").w_full().padding(28.0).gap(6.0).center().radius(14.0).fill(p.t.card).border(p.hair, p.t.card_border)
            .child(text("No dictations match your search.").key("nomatch-title").font(H2).color(p.t.text))
            .child(text("Try a shorter keyword or clear the search box.").key("nomatch-sub").font(SMALL).color(p.muted()))
    } else {
        let today = Local::now().date_naive();
        let yesterday = today.pred_opt();
        let mut l = col().key("history-list").role("list").label("Dictations").w_full().gap(10.0);
        for e in entries {
            let id = e.id;
            let card_key = format!("entry-{id}");
            let memo_ver = (p.dark, p.hair.to_bits(), today, e.at.timestamp_millis(), &e.text, &e.app, e.style, &e.language);
            let card = rune::memo(card_key.clone(), memo_ver, || {
                let ts = when(&e.at, today, yesterday);
                col()
                    .key(card_key)
                    .role("listitem")
                    .w_full()
                    .gap(10.0)
                    .padding(16.0)
                    .radius(14.0)
                    .fill(p.t.card)
                    .border(p.hair, p.t.card_border)
                    .child(
                        row().key("entry-head").w_full().gap(8.0).center_y().flex_wrap()
                            .child(text(ts.clone()).key("entry-when").font(MONO).color(p.muted()))
                            .children(e.app.as_ref().map(|a| chip(p, "entry-app", a, p.volt)))
                            .child(chip(p, "entry-style", e.style.label(), style_tint(p, e.style)))
                            .children(e.language.as_ref().filter(|l| l.as_str() != "en").map(|l| chip(p, "entry-lang", &l.to_uppercase(), p.mint)))
                            .child(spacer())
                            .child(
                                rune_kit::IconButton::new(&I_COPY)
                                    .label(format!("Copy dictation from {ts}"))
                                    .on_press(move |ui: &mut Ui| {
                                        if let Some(entry) = ui.history.iter().find(|h| h.id == id) {
                                            let t = entry.text.clone();
                                            ui.send(Cmd::Copy(t));
                                        }
                                    })
                                    .build(&p.k)
                                    .key("entry-copy"),
                            )
                            .child(
                                rune_kit::IconButton::new(&I_TRASH)
                                    .label(format!("Delete dictation from {ts}"))
                                    .on_press(move |ui: &mut Ui| {
                                        ui.history.retain(|h| h.id != id);
                                        ui.send(Cmd::HistoryDelete(id));
                                    })
                                    .build(&p.k)
                                    .key("entry-delete"),
                            ),
                    )
                    .child(text(e.text.clone()).key("entry-text").w_full().wrap().max_lines(6).font(BODY).color(p.t.text).selectable(true))
            });
            l = l.child(card);
        }
        l
    };

    if ui.confirm_clear {
        overlays.push(super::modal(
            p,
            "clear-dialog",
            "Clear all history?",
            "This deletes every saved dictation from this computer. It can't be undone.",
            row().key("dialog-actions").w_full().gap(8.0).justify_end()
                .child(button(p, "clear-cancel", "Cancel", false, |ui: &mut Ui, _| ui.confirm_clear = false))
                .child(
                    rune_kit::Button::new("Delete everything")
                        .variant(rune_kit::ButtonVariant::Danger)
                        .on_press(|ui: &mut Ui| {
                            ui.confirm_clear = false;
                            ui.history.clear();
                            ui.send(Cmd::HistoryClear);
                        })
                        .build(&p.k)
                        .key("clear-confirm"),
                ),
            |ui| ui.confirm_clear = false,
        ));
    }
    let body = col().key("history").w_full().gap(16.0).child(search).child(list);
    page(p, "page-history", "History", "Everything you've dictated, searchable. Stored only on this computer.", body)
}
