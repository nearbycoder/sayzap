//! About: version, privacy, updates, licenses.

use rune::{El, col, row, text};

use super::brand::*;
use crate::state::{Cmd, Ui};

pub const NOTICES: &str = include_str!("../../../../THIRD_PARTY_NOTICES.md");

pub fn view(ui: &Ui, p: &Paint, _overlays: &mut Vec<El>) -> El {
    let s = &ui.snap;
    let update: El = match (&s.update, &s.update_status) {
        (Some(u), _) if u.paid_upgrade => note(p, "update-note", &format!("Sayzap {} is out. It's a new major version, so it needs a new license.", u.version), p.volt),
        (Some(u), _) => row().key("update-row").w_full().gap(10.0).center_y()
            .child(note(p, "update-note", &format!("Sayzap {} is available.", u.version), p.mint))
            .child(cta(p, "update-install", "Get the update", |ui: &mut Ui, _| ui.send(Cmd::InstallUpdate))),
        (None, Some(msg)) => text(msg.clone()).key("update-status").font(SMALL).color(p.muted()),
        _ => text("").key("update-status"),
    };
    let head = row().key("about-head").gap(16.0).center_y()
        .child(logo(p, 64.0))
        .child(col().key("about-title").gap(4.0)
            .child(text("Sayzap").key("about-name").font(DISPLAY).color(p.t.text))
            .child(text(format!("Version {}{}", sayzap_core::APP_VERSION, if s.test_build { " · test build" } else { "" })).key("about-version").font(MONO).color(p.muted()))
            .child(text(format!("Speech engine: whisper.cpp · Session: {}", s.session)).key("about-engine").font(SMALL).color(p.muted())));
    let privacy = section(p, "privacy", "Privacy", vec![
        col().key("privacy-body").w_full().padding(14.0).gap(6.0)
            .child(text("Your voice and your words never leave this computer. No account, no telemetry, no analytics.").key("privacy-1").wrap().font(BODY).color(p.t.text))
            .child(text("Sayzap only goes online to download the models you choose (from Hugging Face) and, if you leave it on, to check GitHub Releases for updates.").key("privacy-2").wrap().font(SMALL).color(p.muted())),
    ]);
    let actions = row().key("about-actions").gap(8.0).flex_wrap()
        .child(button(p, "check-updates", "Check for updates", false, |ui: &mut Ui, _| ui.send(Cmd::CheckUpdates)))
        .child(button(p, "website", "Website", false, |ui: &mut Ui, _| ui.send(Cmd::OpenUrl(sayzap_core::SITE_URL.into()))))
        .child(button(p, "privacy-policy", "Privacy policy", false, |ui: &mut Ui, _| ui.send(Cmd::OpenUrl(format!("{}/privacy/", sayzap_core::SITE_URL)))))
        .child(button(p, "logs", "Show logs", false, |ui: &mut Ui, _| ui.send(Cmd::RevealLogs)));
    let notices = section(p, "notices", "Open-source software", vec![
        col().key("notices-body").w_full().h(220.0).min_h(0.0).scroll(rune::ScrollSpec::default()).padding(14.0)
            .child(text(NOTICES).key("notices-text").w_full().wrap().font(MONO).color(p.muted()).selectable(true)),
    ]);
    let body = col().key("about").w_full().gap(20.0).child(head).child(update).child(actions).child(privacy).child(notices)
        .child(text("© 2026 Sayzap. Built with Rune — native, GPU-rendered, no Electron.").key("about-copyright").font(SMALL).color(p.muted()));
    page(p, "page-about", "About", "", body)
}
