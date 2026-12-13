//! The main window: sidebar navigation plus one page at a time, or the first-run guide.

pub mod about;
pub mod brand;
pub mod history;
pub mod home;
pub mod models;
pub mod onboarding;
pub mod settings;
pub mod styles;
pub mod vocab;

use rune::tok::space;
use rune::{Color, Cx, El, col, el, icon, row, text};
use sayzap_core::settings::Theme;

use crate::state::{Cmd, MicState, Page, Ui};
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
        let pct = (d.done * 100).checked_div(d.total).unwrap_or(0);
        let name = short_model_name(id);
        return (format!("Downloading {name} · {pct}%"), p.volt);
    }
    if let Some(e) = &s.engine.error {
        return (e.clone(), p.tangerine);
    }
    if s.hotkey_error.is_some() || ui.toggle_hotkey_error.is_some() || !s.accessibility || s.mic == MicState::Denied {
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

fn short_model_name(id: &str) -> &'static str {
    match id {
        "whisper-turbo" => "Whisper v3 Turbo",
        "whisper-turbo-q8" => "Whisper Turbo Q8",
        _ => sayzap_core::models::get(id).map(|m| m.name).unwrap_or("Model"),
    }
}

fn sidebar(ui: &Ui, p: &Paint) -> El {
    let (status, tint) = status_line(ui, p);
    let model = ui
        .snap
        .engine
        .stt
        .as_deref()
        .map(short_model_name)
        .unwrap_or("Local engine");
    let backend = ui.snap.engine.gpu_backend.as_deref().unwrap_or("CPU");
    let memo_key = (p.dark, p.hair.to_bits(), ui.page, status.as_str(), model, backend);
    rune::memo("sidebar", memo_key, || build_sidebar(p, ui.page, &status, tint, model, backend))
}

fn build_sidebar(p: &Paint, active_page: Page, status: &str, tint: Color, model: &'static str, backend: &str) -> El {
    let b = &*BRAND;
    let mut nav = col().key("nav").role("list").label("Sections").gap(3.0).focus_group();
    for page in Page::ALL {
        let selected = active_page == page;
        let ico: &'static rune::Icon = match page {
            Page::Home => &I_HOME,
            Page::History => &I_HISTORY,
            Page::Styles => &I_STYLES,
            Page::Vocabulary => &I_VOCAB,
            Page::Models => &I_MODELS,
            Page::Settings => &I_SETTINGS,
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
                .h(35.0)
                .pl(if selected { 7.0 } else { 10.0 })
                .pr(10.0)
                .gap(10.0)
                .center_y()
                .radius(9.0)
                .fill(if selected { p.volt.alpha(if p.dark { 0.20 } else { 0.12 }) } else { Color::TRANSPARENT })
                .border(if selected { p.hair } else { 0.0 }, p.volt.alpha(if p.dark { 0.28 } else { 0.18 }))
                .hover(p.t.hover)
                .press(p.t.press)
                .cursor(rune::Cursor::Pointer)
                .on_press(move |ui: &mut Ui| {
                    ui.page = page;
                    ui.popup = None;
                    if page == Page::Settings {
                        ui.send(Cmd::RefreshMicrophones);
                    }
                })
                .children(selected.then(|| {
                    el().key("nav-pill")
                        .w(3.0)
                        .h(16.0)
                        .radius(1.5)
                        .linear_gradient(std::f32::consts::PI, [(0.0, b.volt_grad), (1.0, b.pop_grad)])
                        .a11y_hidden()
                }))
                .child(icon(ico, 16.0).color(if selected { p.volt } else { p.muted() }))
                .child(text(page.title()).key("nav-label").font(if selected { rune::TextStyle::new(13.0, 650.0) } else { BODY }).color(if selected { p.t.text } else { p.t.text.alpha(0.86) }).a11y_hidden()),
        );
    }
    let footer = engine_badge(p, model, backend);
    col()
        .key("sidebar")
        .role("navigation")
        .label("Sayzap")
        .w(218.0)
        .h_full()
        .fill(p.sidebar)
        .px(12.0)
        .pt(if cfg!(target_os = "macos") { 44.0 } else { 18.0 })
        .pb(14.0)
        .gap(14.0)
        .child(
            row().key("brand").gap(10.0).center_y().px(4.0)
                .child(logo(p, 32.0))
                .child(text("sayzap").key("wordmark").font(rune::TextStyle::new(20.0, 800.0).family(rune::Family::Named("Bricolage Grotesque")).tracking(-0.4)).color(p.t.text)),
        )
        .child(
            row()
                .key("status")
                .role("status")
                .label(format!("Status: {status}"))
                .w_full()
                .gap(8.0)
                .px(10.0)
                .py(7.0)
                .center_y()
                .radius(10.0)
                .fill(tint.alpha(if p.dark { 0.13 } else { 0.09 }))
                .border(p.hair, tint.alpha(if p.dark { 0.28 } else { 0.22 }))
                .live_region(rune::LiveRegion::Polite)
                .child(el().key("status-dot").size(8.0, 8.0).radius(4.0).fill(tint).a11y_hidden())
                .child(text(status.to_string()).key("status-text").grow(1.0).shrink().min_w(0.0).truncate().font(rune::TextStyle::new(12.0, 550.0)).color(p.t.text).a11y_hidden()),
        )
        .child(nav)
        .child(spacer())
        .child(footer)
}

fn engine_badge(p: &Paint, model: &'static str, backend: &str) -> El {
    col()
        .key("engine-badge")
        .role("button")
        .label(format!("{model}, {backend}, Free and open source"))
        .focusable(true)
        .press_on_return()
        .w_full()
        .gap(6.0)
        .padding(12.0)
        .radius(12.0)
        .fill(p.t.card)
        .border(p.hair, p.t.card_border)
        .hover(p.t.hover)
        .child(
            row().key("engine-badge-head").gap(6.0).center_y()
                .child(icon(&I_SHIELD, 13.0).color(p.mint))
                .child(text("100% on-device").key("engine-badge-title").font(rune::TextStyle::new(12.0, 650.0)).color(p.t.text).a11y_hidden()),
        )
        .child(text(model).key("engine-badge-detail").truncate().font(SMALL).color(p.muted()).a11y_hidden())
        .child(
            row().key("engine-badge-meta").gap(6.0).center_y()
                .child(
                    el().key("engine-backend-pill")
                        .h(18.0)
                        .px(6.0)
                        .center()
                        .radius(5.0)
                        .fill(p.mint.alpha(if p.dark { 0.16 } else { 0.11 }))
                        .child(text(backend).key("engine-backend-text").font(MICRO_MONO).color(p.mint).a11y_hidden()),
                )
                .child(text(format!("v{} · MIT", sayzap_core::APP_VERSION)).key("engine-badge-ver").font(MICRO_MONO).color(p.muted()).a11y_hidden()),
        )
        .on_press(|ui: &mut Ui| ui.page = Page::About)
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
        .fill(Color::BLACK.alpha(0.42))
        .child(
            col().key(key)
                .role("dialog")
                .label(title.to_string())
                .modal(true, dismiss)
                .w(400.0)
                .padding(24.0)
                .gap(14.0)
                .fill(p.t.card)
                .radius(18.0)
                .border(1.0, p.t.card_border)
                .shadow(16.0, 40.0, Color::BLACK.alpha(0.36))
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
