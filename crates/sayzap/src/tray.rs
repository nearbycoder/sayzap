//! The menu-bar / system-tray icon and its menu.

use std::sync::{Arc, Mutex};

use crossbeam_channel::Sender;
use rune::{AppHandle, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};
use sayzap_core::settings::Settings;

use crate::state::{Cmd, Page, Snapshot, Ui};

pub type TraySlot = Arc<Mutex<Option<Tray>>>;

const TEMPLATE_44: &[u8] = include_bytes!("../../../assets/icons/tray-template-44.png");
const COLOR_64: &[u8] = include_bytes!("../../../assets/icons/tray-color-64.png");

fn decode(png_bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    Some((info.width, info.height, buf))
}

pub fn icon() -> TrayIcon {
    if cfg!(target_os = "macos") {
        let (w, h, px) = decode(TEMPLATE_44).expect("bundled tray icon");
        TrayIcon::rgba(w, h, px).template(true)
    } else {
        let (w, h, px) = decode(COLOR_64).expect("bundled tray icon");
        TrayIcon::rgba(w, h, px)
    }
}

fn open(app: &AppHandle<Ui>, page: Option<Page>) {
    if let Some(page) = page {
        app.update(move |ui, _| {
            ui.page = page;
        });
    }
    app.set_dock_icon(true);
    app.open();
}

pub fn create(app: AppHandle<Ui>, cmd: Sender<Cmd>) -> TraySlot {
    let slot: TraySlot = Arc::new(Mutex::new(None));
    let spec = TraySpec::new("io.github.nearbycoder.Sayzap", "Sayzap", icon())
        .tooltip("Sayzap — hold your key and talk")
        .menu(menu(&Snapshot::default(), &Settings::default()));
    let a = app.clone();
    match Tray::new(spec, move |event| match event {
        TrayEvent::Activate { token } => {
            a.set_dock_icon(true);
            match token {
                Some(t) => a.activate(t),
                None => a.open(),
            }
        }
        TrayEvent::Menu(id) => match id.as_str() {
            "toggle" => {
                let _ = cmd.send(Cmd::ToggleDictation);
            }
            "open" => open(&a, Some(Page::Home)),
            "history" => open(&a, Some(Page::History)),
            "settings" => open(&a, Some(Page::Settings)),
            "updates" => {
                let _ = cmd.send(Cmd::CheckUpdates);
                open(&a, Some(Page::About));
            }
            "quit" => {
                let _ = cmd.send(Cmd::Quit);
                a.quit();
            }
            _ => {}
        },
        _ => {}
    }) {
        Ok(t) => *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(t),
        Err(e) => log::warn!("tray unavailable: {e}"),
    }
    slot
}

pub(crate) fn menu(s: &Snapshot, settings: &Settings) -> Vec<TrayItem> {
    let toggle_label = crate::ui::home::hotkey_label(&settings.toggle_hotkey);
    let ready = if s.dictating {
        "Listening…".to_string()
    } else if s.engine.stt.is_some() {
        format!("Ready — hold {}", crate::ui::home::hotkey_label(&settings.ptt_hotkey))
    } else if !s.downloads.is_empty() {
        "Downloading the speech model…".into()
    } else {
        "Getting ready…".into()
    };
    vec![
        TrayItem::Action { id: "status".into(), label: ready, enabled: false },
        TrayItem::Separator,
        TrayItem::action(
            "toggle",
            if s.dictating {
                "Stop dictation".to_string()
            } else if settings.toggle_hotkey.is_empty() {
                "Start dictation".to_string()
            } else {
                format!("Start dictation ({toggle_label})")
            },
        ),
        TrayItem::Separator,
        TrayItem::action("open", "Open Sayzap…"),
        TrayItem::action("history", "History…"),
        TrayItem::action("settings", "Settings…"),
        TrayItem::action("updates", "Check for updates"),
        TrayItem::Separator,
        TrayItem::action("quit", "Quit Sayzap"),
    ]
}

/// Rebuilds the menu when what it shows changed.
pub fn refresh(slot: &TraySlot, s: &Snapshot, settings: &Settings) {
    static LAST: Mutex<Option<Vec<String>>> = Mutex::new(None);
    let items = menu(s, settings);
    let sig: Vec<String> = items.iter().map(|i| format!("{i:?}")).collect();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.as_ref() == Some(&sig) {
        return;
    }
    *last = Some(sig);
    if let Ok(guard) = slot.lock() {
        if let Some(t) = guard.as_ref() {
            t.set_menu(items);
            t.set_tooltip(if s.dictating { "Sayzap — listening" } else { "Sayzap — hold your key and talk" });
        }
    }
}
