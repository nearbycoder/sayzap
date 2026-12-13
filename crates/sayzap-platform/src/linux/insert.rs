//! Text insertion on Linux.
//!
//! X11: XTest typing when the layout can type every character, else clipboard + Ctrl+V (Ctrl+Shift+V
//! in terminals), restoring the previous clipboard text.
//! Wayland: the RemoteDesktop portal types (the desktop asks once, then remembers); without it the
//! text goes on the clipboard and the HUD tells the user to press Ctrl+V.

use std::sync::{Condvar, Mutex, Once};
use std::time::{Duration, Instant};

use sayzap_core::settings::InsertMethod;
use sayzap_core::styles::AppInfo;

use super::portal::RemoteKeyboard;
use crate::{InsertError, Inserted, Session, session};

static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);
static REMOTE: Mutex<Option<RemoteKeyboard>> = Mutex::new(None);

struct PendingRestore {
    ours: String,
    previous: String,
    deadline: Option<Instant>,
}

struct RestoreWorker {
    state: Mutex<Option<PendingRestore>>,
    cv: Condvar,
}

static RESTORE: RestoreWorker = RestoreWorker { state: Mutex::new(None), cv: Condvar::new() };
static RESTORE_THREAD: Once = Once::new();

fn ensure_restore_thread() {
    RESTORE_THREAD.call_once(|| {
        let _ = std::thread::Builder::new().name("clip-restore".into()).spawn(|| {
            let mut guard = RESTORE.state.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                let Some(deadline) = guard.as_ref().and_then(|p| p.deadline) else {
                    guard = RESTORE.cv.wait(guard).unwrap_or_else(|e| e.into_inner());
                    continue;
                };
                let now = Instant::now();
                if now < deadline {
                    let (g, _) = RESTORE.cv.wait_timeout(guard, deadline - now).unwrap_or_else(|e| e.into_inner());
                    guard = g;
                    continue;
                }
                let entry = guard.take().unwrap();
                // Release the mutex BEFORE touching the clipboard IPC lock.
                drop(guard);
                let _ = with_clipboard(|c| {
                    if c.get_text().ok().as_deref() == Some(entry.ours.as_str()) {
                        let _ = c.set_text(entry.previous);
                    }
                });
                guard = RESTORE.state.lock().unwrap_or_else(|e| e.into_inner());
            }
        });
    });
}

const TERMINALS: &[&str] = &["terminal", "konsole", "xterm", "alacritty", "kitty", "tilix", "terminator", "wezterm", "foot", "ghostty", "urxvt", "st-256color", "yakuake", "guake"];

fn is_terminal(app: Option<&AppInfo>) -> bool {
    app.is_some_and(|a| {
        let id = format!("{} {}", a.id, a.name).to_lowercase();
        TERMINALS.iter().any(|t| id.contains(t))
    })
}

fn with_clipboard<R>(f: impl FnOnce(&mut arboard::Clipboard) -> R) -> Result<R, String> {
    let mut guard = CLIPBOARD.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        // Kept alive for the app's lifetime: on X11 the owner must keep serving the selection.
        *guard = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
    }
    Ok(f(guard.as_mut().expect("clipboard")))
}

pub fn set_clipboard_text(text: &str) -> Result<(), String> {
    with_clipboard(|c| c.set_text(text.to_string()).map_err(|e| e.to_string()))?
}

fn stage_transient_paste(text: &str, restore: bool) -> Result<bool, InsertError> {
    if restore {
        ensure_restore_thread();
    }
    let mut pending = RESTORE.state.lock().unwrap_or_else(|e| e.into_inner());
    let previous = if restore {
        let current = with_clipboard(|c| c.get_text().ok()).ok().flatten();
        match (pending.take(), current) {
            (Some(prev), Some(now)) if now == prev.ours => Some(prev.previous),
            (_, cur) => cur,
        }
    } else {
        *pending = None;
        None
    };
    set_clipboard_text(text).map_err(InsertError::Failed)?;
    if let Some(previous) = previous {
        *pending = Some(PendingRestore { ours: text.to_string(), previous, deadline: None });
        Ok(true)
    } else {
        Ok(false)
    }
}

fn schedule_restore(should_schedule: bool) {
    if !should_schedule {
        return;
    }
    let mut pending = RESTORE.state.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(entry) = pending.as_mut() {
        entry.deadline = Some(Instant::now() + Duration::from_millis(700));
        RESTORE.cv.notify_one();
    }
}

fn clear_pending_restore() {
    let mut pending = RESTORE.state.lock().unwrap_or_else(|e| e.into_inner());
    *pending = None;
}

fn token_path() -> std::path::PathBuf {
    sayzap_core::paths::Paths::resolve().config.join("remote-desktop-token")
}

/// Starts the RemoteDesktop session once (asking the user the first time).
pub fn ensure_remote_keyboard() -> Result<(), String> {
    let mut guard = REMOTE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_some() {
        return Ok(());
    }
    let path = token_path();
    let saved = std::fs::read_to_string(&path).ok();
    let (kb, token) = RemoteKeyboard::start(saved.as_deref().map(str::trim))?;
    if let Some(t) = token {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&path, t);
    }
    *guard = Some(kb);
    Ok(())
}

pub fn insert(text: &str, method: &InsertMethod, restore: bool, app: Option<&AppInfo>) -> Result<Inserted, InsertError> {
    let terminal = is_terminal(app);
    match session() {
        Session::Wayland => {
            if ensure_remote_keyboard().is_ok() {
                let mut guard = REMOTE.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(kb) = guard.as_ref() {
                    let paste = matches!(method, InsertMethod::Paste) || (matches!(method, InsertMethod::Auto) && (text.contains('\n') || text.chars().count() > 300));
                    if paste {
                        if let Ok(staged) = stage_transient_paste(text, restore) {
                            std::thread::sleep(Duration::from_millis(40));
                            if kb.paste(terminal).is_ok() {
                                schedule_restore(staged);
                                return Ok(Inserted::Pasted);
                            }
                            // Portal session was revoked or broken; drop it so next call can renegotiate,
                            // clear the staged restore, and leave the text on the clipboard for manual Ctrl+V.
                            clear_pending_restore();
                            *guard = None;
                            return Ok(Inserted::Clipboard);
                        }
                    } else if kb.type_text(text).is_ok() {
                        return Ok(Inserted::Typed);
                    } else {
                        *guard = None;
                    }
                }
            }
            set_clipboard_text(text).map_err(InsertError::Failed)?;
            Ok(Inserted::Clipboard)
        }
        _ => {
            match method {
                InsertMethod::Type => {
                    super::x11::type_text(text).map_err(InsertError::Failed)?;
                    return Ok(Inserted::Typed);
                }
                InsertMethod::Auto if !text.contains('\n') && text.chars().count() <= 240 => {
                    // Single X11 connection + keymap read: types immediately when all chars are in layout.
                    if super::x11::type_text_if_ready(text, true).map_err(InsertError::Failed)? {
                        return Ok(Inserted::Typed);
                    }
                }
                _ => {}
            }
            let staged = stage_transient_paste(text, restore)?;
            std::thread::sleep(Duration::from_millis(40));
            if let Err(e) = super::x11::send_paste(terminal) {
                clear_pending_restore();
                return Err(InsertError::Failed(e));
            }
            schedule_restore(staged);
            Ok(Inserted::Pasted)
        }
    }
}
