//! The main window: sidebar navigation plus one page at a time, or the first-run guide.

pub mod about;
pub mod brand;
pub mod history;
pub mod home;
pub mod license;
pub mod models;
pub mod onboarding;
pub mod settings;
pub mod styles;
pub mod vocab;

use rune::tok::space;
use rune::{Color, Cx, El, col, el, icon, row, text};
use sayzap_core::settings::Theme;

use crate::state::{Cmd, LicenseView, Page, Ui};
use brand::*;

pub fn dark(ui: &Ui, cx: &Cx<Ui>) -> bool {
    ui.dark_override.unwrap_or(match ui.settings.theme {
        Theme::System => cx.system_dark(),
        Theme::Light => false,
        Theme::Dark => true,
    })
}

pub fn view(ui: &Ui, cx: &mut Cx<Ui>) -> El {
    let p = Paint::new(dark(ui, cx), cx.env().scale);
    let mut overlays = Vec::new();
    let body = match ui.onboarding {
        Some(_) => onboarding::view(ui, &p, &mut overlays),
        None => row()
            .key("main")
            .w_full()
            .h_full()
            .child(sidebar(ui, &p))
            .child(el().key("sidebar-rule").w(p.hair).h_full().fill(p.t.separator).a11y_hidden())
            .child(
                col().key("content").grow(1.0).min_w(0.0).h_full().min_h(0.0).child(match ui.page {
                    Page::Home => home::view(ui, &p, &mut overlays),
                    Page::History => history::view(ui, &p, &mut overlays),
                    Page::Styles => styles::view(ui, &p, &mut overlays),
                    Page::Vocabulary => vocab::view(ui, &p, &mut overlays),
                    Page::Models => models::view(ui, &p, &mut overlays),
                    Page::Settings => settings::view(ui, &p, &mut overlays),
                    Page::License => license::view(ui, &p, &mut overlays),
                    Page::About => about::view(ui, &p, &mut overlays),
                }),
            ),
    };
    let window = col().key("window").w_full().h_full().fill(p.bg).child(body);
    rune_kit::root(window, overlays)
}

fn status_line(ui: &Ui, p: &Paint) -> (String, Color) {
    let s = &ui.snap;
    if s.dictating {
        return ("Listening".into(), p.pop);
    }
    if let Some((id, d)) = s.downloads.iter().find(|(_, d)| d.error.is_none()) {
        let pct = if d.total > 0 { d.done * 100 / d.total } else { 0 };
        let name = sayzap_core::models::get(id).map(|m| m.name).unwrap_or("model");
        return (format!("Downloading {name} · {pct}%"), p.volt);
    }
    if let Some(e) = &s.engine.error {
        return (e.clone(), p.tangerine);
    }
    if s.hotkey_error.is_some() || !s.accessibility {
        return ("Needs attention".into(), p.tangerine);
    }
    if s.engine.ready && s.engine.stt.is_some() {
        return ("Ready".into(), p.mint);
    }
    if !s.engine.loading.is_empty() {
        return ("Loading models…".into(), p.volt);
    }
    ("Starting…".into(), p.muted())
}

fn sidebar(ui: &Ui, p: &Paint) -> El {
    let (status, tint) = status_line(ui, p);
    let mut nav = col().key("nav").role("list").label("Sections").gap(2.0).focus_group();
    for page in Page::ALL {
        let selected = ui.page == page;
        let ico: &'static rune::Icon = match page {
            Page::Home => &I_HOME,
            Page::History => &I_HISTORY,
            Page::Styles => &I_STYLES,
            Page::Vocabulary => &I_VOCAB,
            Page::Models => &I_MODELS,
            Page::Settings => &I_SETTINGS,
            Page::License => &I_KEY,
            Page::About => &I_INFO,
        };
        nav = nav.child(
            row()
                .key(page.key())
                .role("listitem")
                .label(page.title())
                .focusable(true)
                .focus_selected(selected)
                .current_if(selected)
                .h(32.0)
                .px(10.0)
                .gap(10.0)
                .center_y()
                .radius(8.0)
                .fill(if selected { p.volt.alpha(if p.dark { 0.22 } else { 0.12 }) } else { Color::TRANSPARENT })
                .hover(p.t.hover)
                .press(p.t.press)
                .cursor(rune::Cursor::Pointer)
                .on_press(move |ui: &mut Ui| {
                    ui.page = page;
                    ui.popup = None;
                })
                .child(icon(ico, 16.0).color(if selected { p.volt } else { p.muted() }))
                .child(text(page.title()).key("nav-label").font(if selected { rune::TextStyle::new(13.0, 600.0) } else { BODY }).color(p.t.text).a11y_hidden()),
        );
    }
    let license = license_badge(ui, p);
    col()
        .key("sidebar")
        .role("navigation")
        .label("Sayzap")
        .w(212.0)
        .h_full()
        .fill(p.sidebar)
        .px(12.0)
        .pt(18.0)
        .pb(14.0)
        .gap(14.0)
        .child(
            row().key("brand").gap(10.0).center_y().px(4.0)
                .child(logo(p, 30.0))
                .child(text("sayzap").key("wordmark").font(rune::TextStyle::new(20.0, 800.0).family(rune::Family::Named("Bricolage Grotesque")).tracking(-0.3)).color(p.t.text)),
        )
        .child(
            row().key("status").role("status").label(format!("Status: {status}")).gap(8.0).center_y().px(6.0).live_region(rune::LiveRegion::Polite)
                .child(el().key("status-dot").size(8.0, 8.0).radius(4.0).fill(tint).a11y_hidden())
                .child(text(status).key("status-text").truncate().font(SMALL).color(p.muted()).a11y_hidden()),
        )
        .child(nav)
        .child(spacer())
        .child(license)
}

fn license_badge(ui: &Ui, p: &Paint) -> El {
    let (title, detail, show_buy) = match &ui.snap.license {
        Some(LicenseView::Licensed { email, test, .. }) => (if *test { "Licensed (test key)".to_string() } else { "Licensed".to_string() }, email.clone(), false),
        Some(LicenseView::Trial { days_left }) => (format!("Trial · {days_left} day{} left", if *days_left == 1 { "" } else { "s" }), "Everything included".into(), true),
        Some(LicenseView::Free { seconds_left }) => ("Free plan".into(), format!("{} of 5:00 left today", sayzap_core::licensing::mmss(*seconds_left)), true),
        None => ("".into(), "".into(), false),
    };
    col()
        .key("license-badge")
        .w_full()
        .gap(8.0)
        .padding(12.0)
        .radius(12.0)
        .fill(p.t.card)
        .border(p.hair, p.t.card_border)
        .child(text(title).key("license-title").font(rune::TextStyle::new(12.5, 650.0)).color(p.t.text))
        .child(text(detail).key("license-detail").truncate().font(SMALL).color(p.muted()))
        .children(show_buy.then(|| {
            cta(p, "sidebar-buy", "Buy Sayzap — $49", |ui: &mut Ui, _| ui.send(Cmd::OpenUrl(sayzap_core::BUY_URL.into())))
        }))
        .on_press(|ui: &mut Ui| ui.page = Page::License)
        .cursor(rune::Cursor::Pointer)
        .mt(space::S1)
}

/// Rounds the window when a modal is up (used by pages for confirmation sheets).
pub fn modal(p: &Paint, key: &'static str, title: &str, body: &str, actions: El, dismiss: fn(&mut Ui)) -> El {
    el().key("backdrop")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .fill(Color::BLACK.alpha(0.36))
        .child(
            col().key(key)
                .role("dialog")
                .label(title.to_string())
                .modal(true, dismiss)
                .w(380.0)
                .padding(24.0)
                .gap(12.0)
                .fill(p.t.card)
                .radius(16.0)
                .border(p.hair, p.t.card_border)
                .shadow(12.0, 36.0, Color::BLACK.alpha(0.3))
                .child(text(title.to_string()).key("dialog-title").role("heading").level(2).font(H2).color(p.t.text))
                .child(text(body.to_string()).key("dialog-body").w_full().wrap().font(BODY).color(p.muted()))
                .child(actions),
        )
}

trait CurrentIf {
    fn current_if(self, on: bool) -> Self;
}

impl CurrentIf for El {
    fn current_if(self, on: bool) -> Self {
        if on { self.current(rune::Current::Page) } else { self }
    }
}
