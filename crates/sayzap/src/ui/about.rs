//! About: version, open-source license, source link, updates, privacy and third-party notices.

use rune::{El, col, el, row, text};
use rune_kit::ScrollBar;

use super::brand::*;
use crate::state::{Cmd, Ui};

pub const NOTICES: &str = include_str!("../../../../THIRD_PARTY_NOTICES.md");

const CREDITS: &[(&str, &str, &str)] = &[
    ("OpenAI Whisper & whisper.cpp", "Speech recognition engine", "MIT"),
    ("Qwen3.5 & llama.cpp", "On-device cleanup & rewrite models", "Apache-2.0 / MIT"),
    ("Silero VAD v6.2", "Bundled voice-activity detection", "MIT"),
    ("Rune", "Native GPU-rendered Rust UI framework", "MIT"),
    ("Bricolage Grotesque, Inter & JetBrains Mono", "Bundled self-hosted typefaces", "OFL-1.1"),
];
const CREDIT_KEYS: [&str; 5] = ["credit-0", "credit-1", "credit-2", "credit-3", "credit-4"];

pub fn view(ui: &Ui, p: &Paint, _overlays: &mut Vec<El>) -> El {
    let s = &ui.snap;
    let update: Option<El> = match (&s.update, &s.update_status) {
        (Some(u), status) => {
            let summary = match status {
                Some(msg) => format!("Sayzap {} is available — {msg}", u.version),
                None => format!("Sayzap {} is available. {}", u.version, u.notes.lines().next().unwrap_or("")),
            };
            let tint = if status.as_deref().is_some_and(|m| m.contains("failed")) { p.tangerine } else { p.mint };
            let action = if s.update_downloading {
                rune_kit::Button::new("Downloading…")
                    .variant(rune_kit::ButtonVariant::Neutral)
                    .disabled(true)
                    .build(&p.k)
                    .key("update-install")
            } else {
                cta(p, "update-install", "Get the update", |ui: &mut Ui, _| ui.send(Cmd::InstallUpdate))
            };
            Some(note_with(p, "update-note", &summary, tint, Some(action)))
        }
        (None, Some(msg)) => Some(note(p, "update-status", msg, p.volt)),
        _ => None,
    };

    let head = col()
        .key("about-hero")
        .w_full()
        .radius(18.0)
        .clip_rounded(18.0)
        .fill(p.t.card)
        .border(p.hair, p.t.card_border)
        .child(spectrum_bar("about-spectrum", 3.0))
        .child(
            col().key("about-hero-inner").w_full().padding(20.0).gap(16.0)
                .child(
                    row().key("about-head").w_full().gap(16.0).center_y().flex_wrap()
                        .child(logo(p, 62.0))
                        .child(
                            col().key("about-title").grow(1.0).min_w(0.0).gap(5.0)
                                .child(
                                    row().key("about-name-row").gap(10.0).center_y().flex_wrap()
                                        .child(text("Sayzap").key("about-name").font(DISPLAY).color(p.t.text))
                                        .child(chip(p, "about-foss", "Free and open source (MIT)", p.mint)),
                                )
                                .child(text(format!("Version {} · Speech engine: whisper.cpp · Session: {}", sayzap_core::APP_VERSION, s.session)).key("about-version").font(MONO).color(p.muted())),
                        ),
                )
                .child(
                    row().key("about-actions").gap(8.0).flex_wrap()
                        .child(button(p, "check-updates", "Check for updates", true, |ui: &mut Ui, _| ui.send(Cmd::CheckUpdates)))
                        .child(button(p, "source-code", "View source on GitHub", false, |ui: &mut Ui, _| ui.send(Cmd::OpenUrl(sayzap_core::SOURCE_URL.into()))))
                        .child(button(p, "website", "Website", false, |ui: &mut Ui, _| ui.send(Cmd::OpenUrl(sayzap_core::SITE_URL.into()))))
                        .child(button(p, "privacy-policy", "Privacy policy", false, |ui: &mut Ui, _| ui.send(Cmd::OpenUrl(format!("{}/privacy/", sayzap_core::SITE_URL)))))
                        .child(button(p, "logs", "Show logs", false, |ui: &mut Ui, _| ui.send(Cmd::RevealLogs))),
                ),
        );

    let privacy = section(p, "privacy", "Privacy", vec![
        col().key("privacy-body").w_full().padding(14.0).gap(6.0)
            .child(text("Your voice and your words never leave this computer. No account, no telemetry, no analytics.").key("privacy-1").wrap().font(BODY).color(p.t.text))
            .child(text("Sayzap only goes online to download the models you choose (from Hugging Face) and, if you leave it on, to check GitHub Releases for updates.").key("privacy-2").wrap().font(SMALL).color(p.muted())),
    ]);

    let theme_key = (p.dark, p.hair.to_bits());
    let credits = rune::memo("credits", theme_key, || {
        let credit_rows: Vec<El> = CREDITS
            .iter()
            .enumerate()
            .map(|(i, (name, desc, lic))| {
                row_item(
                    p,
                    CREDIT_KEYS[i],
                    name,
                    Some(desc),
                    el().key("credit-lic").h(22.0).px(8.0).center().radius(6.0).fill(p.surface_inset)
                        .child(text(*lic).font(MICRO_MONO).color(p.muted())),
                )
            })
            .collect();
        section(p, "credits", "Built with open source", credit_rows)
    });

    let notices = rune::memo("notices", theme_key, || {
        section(p, "notices", "Full third-party notices", vec![
            col().key("notices-wrap").w_full().padding(10.0).child(
                col().key("notices-body")
                    .w_full()
                    .h(180.0)
                    .min_h(0.0)
                    .radius(10.0)
                    .clip_rounded(10.0)
                    .fill(p.surface_inset)
                    .border(p.hair, p.t.separator)
                    .scroll(rune::ScrollSpec::default())
                    .child(
                        col().key("notices-pad").w_full().padding(14.0)
                            .child(text(NOTICES).key("notices-text").w_full().wrap().font(MONO).color(p.muted()).selectable(true)),
                    )
                    .scroll_bar(&p.k),
            ),
        ])
    });

    let body = col().key("about").w_full().gap(18.0)
        .child(head)
        .children(update)
        .child(privacy)
        .child(credits)
        .child(notices)
        .child(text("© 2026 nearbycoder and contributors · MIT License. Built with Rune — native, GPU-rendered, no Electron.").key("about-copyright").font(SMALL).color(p.muted()));
    page(p, "page-about", "About", "", body)
}
