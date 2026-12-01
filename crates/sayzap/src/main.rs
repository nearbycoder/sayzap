//! Sayzap: hold a key, say it, zap — it's typed. On-device dictation for Windows, macOS and Linux.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod controller;
mod hud;
mod logging;
mod reel;
mod scenes;
mod shortcuts;
mod state;
mod tray;
mod ui;

use rune::{App, AppSpec, LiveText, OverlayOptions, OverlaySpec, TextEdit, Tx, WindowOptions};
use sayzap_core::paths::Paths;
use sayzap_core::settings::Settings;

use crate::controller::{Controller, Ports};
use crate::hud::{Hud, Waveform};
use crate::state::{Cmd, Page, Ui};

pub const APP_ID: &str = "io.github.nearbycoder.sayzap";
const WINDOW: (f32, f32) = (960.0, 700.0);

/// Rune's headless tooling flags: when present the app renders a scene and exits, with no
/// controller, microphone, tray or single-instance check.
fn is_headless(args: &[String]) -> bool {
    const FLAGS: &[&str] = &["--snap", "--tree", "--script", "--list-scenes", "--list-windows", "--trace", "--strip", "--video", "--html", "--desktop", "--frames", "--out"];
    args.iter().any(|a| FLAGS.iter().any(|f| a == f || a.starts_with(&format!("{f}="))))
}

fn demo_ui() -> Ui {
    let mut ui = Ui::new(Settings::default());
    scenes::home(&mut ui);
    ui
}

fn spec(init: fn() -> Ui) -> AppSpec<Ui> {
    AppSpec::<Ui> {
        scenes: scenes::SCENES,
        fonts: ui::brand::FONTS,
        families: ui::brand::FAMILIES,
        min_size: Some((780.0, 560.0)),
        ..AppSpec::new("Sayzap", WINDOW, init, ui::view)
    }
}

pub(crate) fn on_open_url(ui: &mut Ui, url: &str, _tx: &mut Tx) {
    // Only our own activation links; everything else is ignored.
    if let Some(key) = sayzap_license::key_from_deep_link(url) {
        ui.page = Page::License;
        ui.license_edit = TextEdit::new(&key);
        ui.license_message = None;
        ui.send(Cmd::Activate(key));
        if let Some(app) = &ui.app {
            app.set_dock_icon(true);
            app.open();
        }
    }
}

fn on_close(ui: &mut Ui, _tx: &mut Tx) {
    // Back to a menu-bar-only app.
    if let Some(app) = &ui.app {
        app.set_dock_icon(false);
    }
}

fn hud_preview() {
    let spec = AppSpec::<Hud> {
        scenes: scenes::HUD_SCENES,
        fonts: ui::brand::FONTS,
        families: ui::brand::FAMILIES,
        poll: Some(hud::demo_poll),
        ..AppSpec::new("Sayzap HUD", hud::SIZE, Hud::preview, hud::view)
    };
    App::new(spec).window_options(WindowOptions { transparent: true, borderless: true, ..Default::default() }).run();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--hud-preview") {
        if rune::tooling::flags().is_empty() {
            eprintln!("This build has no headless tooling; rebuild with `--features tooling`.");
            std::process::exit(2);
        }
        return hud_preview();
    }
    if args.iter().any(|a| a == "--demo-reel") {
        if rune::tooling::flags().is_empty() {
            eprintln!("This build has no headless tooling; rebuild with `--features tooling`.");
            std::process::exit(2);
        }
        return reel::run();
    }
    if is_headless(&args) {
        if rune::tooling::flags().is_empty() {
            eprintln!("This build has no headless tooling; rebuild with `--features tooling` to render scenes.");
            std::process::exit(2);
        }
        // Scenes and tests: the real views with demo data.
        App::new(spec(demo_ui)).on_open_url(on_open_url).run();
        return;
    }

    rune::url_schemes(["sayzap"]);
    if !rune::single_instance(APP_ID) {
        // Another Sayzap is running; it received our arguments (e.g. an activation link).
        return;
    }
    rune::prewarm_gpu();
    let paths = Paths::resolve();
    if let Err(e) = paths.ensure() {
        eprintln!("Sayzap can't create its data folders: {e}");
    }
    logging::init(&paths.logs);
    let settings = Settings::load(&paths.settings_file());
    let background = args.iter().any(|a| a == "--background");
    let show_window = !settings.onboarding_done || !background;

    let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded::<Cmd>();
    let mut app = App::new(spec(|| Ui::new(Settings::default())))
        .keep_running()
        .app_id(APP_ID)
        .on_open_url(on_open_url)
        .on_close(on_close);
    if cfg!(target_os = "macos") {
        app = app.accessory();
    }
    if !show_window {
        app = app.windowless();
    }
    let handle = app.handle();

    let wave = Waveform::new();
    let elapsed = LiveText::new("0:00");
    let hud_handle = app.overlay(
        OverlaySpec { name: "sayzap-hud", size: hud::SIZE, edge: controller::hud_edge_for(&settings), margin: 72.0, align: rune::Align::Center, inset: 0.0, interactive: false, view: hud::view }
            .options(OverlayOptions { prewarm: true, ..Default::default() }),
        Hud::new(wave.clone(), elapsed.clone()),
    );
    let tray = tray::create(handle.clone(), cmd_tx.clone());

    let init_settings = settings.clone();
    let init_handle = handle.clone();
    let init_tx = cmd_tx.clone();
    app = app.init(move || {
        let mut ui = Ui::new(init_settings);
        ui.ctrl = Some(init_tx);
        ui.app = Some(init_handle);
        ui
    });
    // Runs on the app thread once the loop starts: register the start/stop shortcut, show the
    // Dock icon while the window is up.
    handle.update(move |ui, _| {
        shortcuts::register_toggle(ui);
        if show_window {
            if let Some(a) = &ui.app {
                a.set_dock_icon(true);
            }
        }
    });

    let _controller = Controller::spawn(paths, settings, Ports { ui: Some(handle.clone()), hud: Some(hud_handle), tray: Some(tray.clone()) }, wave, elapsed, cmd_rx);
    app.run();
    let _ = cmd_tx.send(Cmd::Quit);
    drop(tray.lock().unwrap_or_else(|e| e.into_inner()).take());
}

#[cfg(test)]
mod tests;
