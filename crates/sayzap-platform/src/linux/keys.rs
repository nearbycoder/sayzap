//! Hold-to-talk on Linux: XInput2 raw events on X11; the GlobalShortcuts portal on Wayland (where
//! apps can't see global keys any other way — and where only chords can be bound).

use crossbeam_channel::Sender;

use crate::keys::{HotkeySpec, KeyInput, WatchError, WatchHandle, now_ms};
use crate::{Session, session};

pub fn watch(spec: &HotkeySpec, sink: Sender<KeyInput>) -> Result<WatchHandle, WatchError> {
    match session() {
        Session::Wayland => {
            let trigger = super::portal::xdg_trigger(spec).ok_or_else(|| {
                WatchError::Unsupported("on Wayland, hold-to-talk needs a key combination such as Ctrl+Alt+Space (the desktop binds it)".into())
            })?;
            let guard = super::portal::global_shortcuts(
                &[super::portal::Shortcut { id: "sayzap-hold-to-talk", description: "Sayzap: hold to talk", trigger: &trigger }],
                move |_, pressed| {
                    let t = now_ms();
                    let _ = sink.send(if pressed { KeyInput::Down(t) } else { KeyInput::Up(t) });
                },
            )
            .map_err(WatchError::Unsupported)?;
            Ok(WatchHandle::new(move || drop(guard)))
        }
        _ => super::x11::watch(spec, sink),
    }
}
