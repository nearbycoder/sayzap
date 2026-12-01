//! Text insertion on Linux.
//!
//! X11: XTest typing when the layout can type every character, else clipboard + Ctrl+V (Ctrl+Shift+V
//! in terminals), restoring the previous clipboard text.
//! Wayland: the RemoteDesktop portal types (the desktop asks once, then remembers); without it the
//! text goes on the clipboard and the HUD tells the user to press Ctrl+V.

use std::sync::Mutex;
use std::time::Duration;

use sayzap_core::settings::InsertMethod;
use sayzap_core::styles::AppInfo;

use super::portal::RemoteKeyboard;
use crate::{InsertError, Inserted, Session, session};

static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);
static REMOTE: Mutex<Option<RemoteKeyboard>> = Mutex::new(None);

const TERMINALS: &[&str] = &["terminal", "konsole", "xterm", "alacritty", "kitty", "tilix", "terminator", "wezterm", "foot", "ghostty", "urxvt", "st-256color", "yakuake", "guake"];

fn is_terminal(app: Option<&AppInfo>) -> bool {
    app.is_some_and(|a| {
        let id = format!("{} {}", a.id, a.name).to_lowercase();
        TERMINALS.iter().any(|t| id.contains(t))
    })
}

fn with_clipboard<R>(f: impl FnOnce(&mut arboard::Clipboard) -> R) -> Result<R, String> {
    let mut guard = CLIPBOARD.lock().map_err(|e| e.to_string())?;
    if guard.is_none() {
        // Kept alive for the app's lifetime: on X11 the owner must keep serving the selection.
        *guard = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
    }
    Ok(f(guard.as_mut().expect("clipboard")))
}

pub fn set_clipboard_text(text: &str) -> Result<(), String> {
    with_clipboard(|c| c.set_text(text.to_string()).map_err(|e| e.to_string()))?
}

fn token_path() -> std::path::PathBuf {
    sayzap_core::paths::Paths::resolve().config.join("remote-desktop-token")
}

/// Starts the RemoteDesktop session once (asking the user the first time).
pub fn ensure_remote_keyboard() -> Result<(), String> {
    let mut guard = REMOTE.lock().map_err(|e| e.to_string())?;
    if guard.is_some() {
        return Ok(());
    }
    let saved = std::fs::read_to_string(token_path()).ok();
    let (kb, token) = RemoteKeyboard::start(saved.as_deref().map(str::trim))?;
    if let Some(t) = token {
        let _ = std::fs::create_dir_all(token_path().parent().unwrap_or(std::path::Path::new(".")));
        let _ = std::fs::write(token_path(), t);
    }
    *guard = Some(kb);
    Ok(())
}

pub fn insert(text: &str, method: &InsertMethod, restore: bool, app: Option<&AppInfo>) -> Result<Inserted, InsertError> {
    let terminal = is_terminal(app);
    match session() {
        Session::Wayland => {
            if ensure_remote_keyboard().is_ok() {
                let guard = REMOTE.lock().map_err(|e| InsertError::Failed(e.to_string()))?;
                if let Some(kb) = guard.as_ref() {
                    let paste = matches!(method, InsertMethod::Paste) || (matches!(method, InsertMethod::Auto) && (text.contains('\n') || text.chars().count() > 300));
                    if paste && set_clipboard_text(text).is_ok() {
                        kb.paste(terminal).map_err(InsertError::Failed)?;
                        return Ok(Inserted::Pasted);
                    }
                    kb.type_text(text).map_err(InsertError::Failed)?;
                    return Ok(Inserted::Typed);
                }
            }
            set_clipboard_text(text).map_err(InsertError::Failed)?;
            Ok(Inserted::Clipboard)
        }
        _ => {
            let paste = match method {
                InsertMethod::Paste => true,
                InsertMethod::Type => false,
                InsertMethod::Auto => text.contains('\n') || text.chars().count() > 240 || !super::x11::typeable(text),
            };
            if !paste {
                super::x11::type_text(text).map_err(InsertError::Failed)?;
                return Ok(Inserted::Typed);
            }
            let previous = if restore { with_clipboard(|c| c.get_text().ok()).ok().flatten() } else { None };
            set_clipboard_text(text).map_err(InsertError::Failed)?;
            std::thread::sleep(Duration::from_millis(40));
            super::x11::send_paste(terminal).map_err(InsertError::Failed)?;
            if let Some(prev) = previous {
                let ours = text.to_string();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(700));
                    let unchanged = with_clipboard(|c| c.get_text().ok()).ok().flatten().is_some_and(|now| now == ours);
                    if unchanged {
                        let _ = set_clipboard_text(&prev);
                    }
                });
            }
            Ok(Inserted::Pasted)
        }
    }
}
