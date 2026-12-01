//! License: trial status, buying, activating, and moving a license to another computer.

use rune::{Color, El, TextStyle, col, row, text};

use super::brand::*;
use crate::state::{Cmd, LicenseView, Ui};

pub fn view(ui: &Ui, p: &Paint, _overlays: &mut Vec<El>) -> El {
    let status: El = match &ui.snap.license {
        Some(LicenseView::Licensed { email, short_id, test }) => col().key("licensed").w_full().gap(10.0).padding(20.0).radius(16.0)
            .fill(p.mint.alpha(if p.dark { 0.12 } else { 0.08 })).border(1.0, p.mint.alpha(0.5)).role("status")
            .child(row().key("licensed-head").gap(10.0).center_y()
                .child(rune::icon(&I_SHIELD, 20.0).color(p.mint))
                .child(text("Sayzap is yours").key("licensed-title").font(H1).color(p.t.text))
                .children(test.then(|| chip(p, "test-chip", "Test key", p.tangerine))))
            .child(text(format!("Licensed to {email} · {short_id}")).key("licensed-to").font(BODY).color(p.t.text).selectable(true))
            .child(text("Every 1.x update is included. Use it on up to 3 of your own computers.").key("licensed-terms").wrap().font(SMALL).color(p.muted()))
            .child(row().key("licensed-actions").gap(8.0).pt(4.0)
                .child(button(p, "deactivate", "Deactivate on this computer", false, |ui: &mut Ui, _| ui.send(Cmd::Deactivate)))),
        Some(LicenseView::Trial { days_left }) => status_card(p, "trial", &format!("Free trial · {days_left} day{} left", if *days_left == 1 { "" } else { "s" }),
            "Everything is unlocked during the trial. Afterwards you keep 5 free minutes of dictation every day, forever.", p.volt),
        Some(LicenseView::Free { seconds_left }) => status_card(p, "free", "Free plan",
            &format!("{} of today's 5 free minutes left. Resets at midnight. A license removes the limit.", sayzap_core::licensing::mmss(*seconds_left)), p.tangerine),
        None => status_card(p, "loading", "Checking…", "", p.muted()),
    };
    let licensed = matches!(ui.snap.license, Some(LicenseView::Licensed { .. }));

    let buy = (!licensed).then(|| {
        col().key("buy-card").w_full().gap(14.0).padding(22.0).radius(18.0).fill(p.t.card).border(p.hair, p.t.card_border).shadow(2.0, 12.0, p.t.shadow)
            .child(row().key("price").gap(10.0).center_y()
                .child(text("$49").key("price-now").font(TextStyle::new(34.0, 800.0).family(rune::Family::Named("Bricolage Grotesque"))).color(p.t.text))
                .child(text("$69").key("price-was").font(TextStyle::new(18.0, 500.0)).color(p.muted()).strike(0, 3, None).label("Regular price 69 dollars"))
                .child(chip(p, "launch-chip", "Launch price", p.pop)))
            .child(text("One payment. No subscription. Every 1.x update, on up to 3 of your computers — Windows, Mac or Linux. 14-day refund, no questions asked.").key("buy-copy").wrap().font(BODY).color(p.muted()))
            .child(row().key("buy-actions").gap(10.0).center_y()
                .child(cta(p, "buy", "Buy Sayzap", |ui: &mut Ui, _| ui.send(Cmd::OpenUrl(sayzap_core::BUY_URL.into()))))
                .child(text("Opens the secure checkout in your browser.").key("buy-note").font(SMALL).color(p.muted())))
    });

    let activate = (!licensed).then(|| {
        let msg = ui.license_message.as_ref().map(|(ok, m)| note(p, "license-message", m, if *ok { p.mint } else { p.tangerine }));
        col().key("activate").w_full().gap(10.0)
            .child(text("Have a license key?").key("activate-title").role("heading").level(2).font(H2).color(p.t.text))
            .child(text("Click the activation link in your receipt, or paste the key here.").key("activate-help").font(SMALL).color(p.muted()))
            .child(
                rune_kit::TextArea::new(&ui.license_edit)
                    .label("License key")
                    .placeholder("SZ1-…")
                    .on_edit(|ui: &mut Ui| &mut ui.license_edit)
                    .build(&p.k)
                    .key("license-input")
                    .w_full()
                    .min_h(72.0),
            )
            .children(msg)
            .child(row().key("activate-actions").gap(10.0).center_y()
                .child(button(p, "activate-button", "Activate", true, |ui: &mut Ui, _| {
                    let key = ui.license_edit.text.trim().to_string();
                    if key.is_empty() {
                        ui.license_message = Some((false, "Paste your license key first.".into()));
                    } else {
                        ui.send(Cmd::Activate(key));
                    }
                }))
                .child(link(p, "recover", "Lost your key?", |ui: &mut Ui, _| ui.send(Cmd::OpenUrl(sayzap_core::RECOVER_URL.into())))))
    });

    let transfer = ui.transfer_key.as_ref().map(|key| {
        let k = key.clone();
        col().key("transfer").w_full().gap(8.0).padding(16.0).radius(14.0).fill(p.t.card).border(p.hair, p.t.card_border)
            .child(text("Deactivated. Here's your key for the next computer:").key("transfer-title").font(LABEL).color(p.t.text))
            .child(text(key.clone()).key("transfer-key").w_full().wrap_anywhere().font(MONO).color(p.t.text).selectable(true))
            .child(button(p, "transfer-copy", "Copy key", false, move |ui: &mut Ui, _| ui.send(Cmd::Copy(k.clone()))))
    });

    let test_note = ui.snap.test_build.then(|| {
        note(p, "test-build", "This is a pre-release test build: it accepts test-mode license keys only. Payments aren't live yet.", p.tangerine)
    });

    let body = col().key("license").w_full().gap(20.0).child(status).children(test_note).children(transfer).children(buy).children(activate);
    page(p, "page-license", "License", "", body)
}

fn status_card(p: &Paint, key: &str, title: &str, body: &str, tint: Color) -> El {
    col().key(format!("status-{key}")).w_full().gap(8.0).padding(20.0).radius(16.0)
        .fill(tint.alpha(if p.dark { 0.12 } else { 0.07 })).border(1.0, tint.alpha(0.45)).role("status")
        .child(text(title.to_string()).key("status-title").font(H1).color(p.t.text))
        .children((!body.is_empty()).then(|| text(body.to_string()).key("status-body").wrap().font(BODY).color(p.muted())))
}
