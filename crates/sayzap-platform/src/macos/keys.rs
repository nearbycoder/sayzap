//! Hold-to-talk key watching with a CGEventTap.
//!
//! An *active* tap (kCGEventTapOptionDefault) needs only the Accessibility permission Sayzap
//! already asks for (a listen-only tap would need Input Monitoring too), and lets a chord's
//! trigger key be swallowed so it doesn't also type into the app.

#![allow(non_upper_case_globals)]

use std::ffi::c_void;

use crossbeam_channel::Sender;

use super::ffi::*;
use crate::keys::{HotkeySpec, Key, KeyInput, Modifier, Mods, WatchError, WatchHandle, now_ms};

const KC_ESCAPE: i64 = 53;

/// macOS virtual keycode for a chord key.
fn keycode(key: &Key) -> Option<i64> {
    Some(match key {
        Key::Space => 49,
        Key::Enter => 36,
        Key::Tab => 48,
        Key::Backquote => 50,
        Key::F(n) => match n {
            1 => 122,
            2 => 120,
            3 => 99,
            4 => 118,
            5 => 96,
            6 => 97,
            7 => 98,
            8 => 100,
            9 => 101,
            10 => 109,
            11 => 103,
            12 => 111,
            13 => 105,
            14 => 107,
            15 => 113,
            16 => 106,
            17 => 64,
            18 => 79,
            19 => 80,
            20 => 90,
            _ => return None,
        },
        Key::Char(c) => match c.to_ascii_lowercase() {
            'a' => 0,
            's' => 1,
            'd' => 2,
            'f' => 3,
            'h' => 4,
            'g' => 5,
            'z' => 6,
            'x' => 7,
            'c' => 8,
            'v' => 9,
            'b' => 11,
            'q' => 12,
            'w' => 13,
            'e' => 14,
            'r' => 15,
            'y' => 16,
            't' => 17,
            '1' => 18,
            '2' => 19,
            '3' => 20,
            '4' => 21,
            '6' => 22,
            '5' => 23,
            '9' => 25,
            '7' => 26,
            '8' => 28,
            '0' => 29,
            'o' => 31,
            'u' => 32,
            'i' => 34,
            'p' => 35,
            'l' => 37,
            'j' => 38,
            'k' => 40,
            'n' => 45,
            'm' => 46,
            _ => return None,
        },
    })
}

/// (keycode, device-dependent flag bit) for a lone modifier.
fn modifier_key(m: Modifier) -> (i64, u64) {
    match m {
        Modifier::RightCtrl => (62, NX_DEVICERCTLKEYMASK),
        Modifier::LeftCtrl => (59, NX_DEVICELCTLKEYMASK),
        Modifier::RightAlt => (61, NX_DEVICERALTKEYMASK),
        Modifier::LeftAlt => (58, NX_DEVICELALTKEYMASK),
        Modifier::RightShift => (60, NX_DEVICERSHIFTKEYMASK),
        Modifier::LeftShift => (56, NX_DEVICELSHIFTKEYMASK),
        Modifier::RightMeta => (54, NX_DEVICERCMDKEYMASK),
        Modifier::LeftMeta => (55, NX_DEVICELCMDKEYMASK),
        Modifier::Fn => (63, kCGEventFlagMaskSecondaryFn),
    }
}

fn mods_from_flags(flags: u64) -> Mods {
    Mods {
        ctrl: flags & kCGEventFlagMaskControl != 0,
        alt: flags & kCGEventFlagMaskAlternate != 0,
        shift: flags & kCGEventFlagMaskShift != 0,
        meta: flags & kCGEventFlagMaskCommand != 0,
    }
}

enum Target {
    Modifier { keycode: i64, bit: u64 },
    Chord { keycode: i64, mods: Mods },
}

struct TapState {
    target: Target,
    sink: Sender<KeyInput>,
    port: CFMachPortRef,
    held: bool,
}

unsafe extern "C" fn callback(_proxy: CGEventTapProxy, kind: u32, event: CGEventRef, user_info: *mut c_void) -> CGEventRef {
    // SAFETY: `user_info` is the TapState boxed for the tap's lifetime; the tap runs on one thread.
    let st = unsafe { &mut *(user_info as *mut TapState) };
    if kind == kCGEventTapDisabledByTimeout || kind == kCGEventTapDisabledByUserInput {
        // SAFETY: re-enabling our own live tap.
        unsafe { CGEventTapEnable(st.port, true) };
        return event;
    }
    // SAFETY: `event` is a live CGEvent for the duration of the callback.
    let (keycode, flags, autorepeat, tagged) = unsafe {
        (
            CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode),
            CGEventGetFlags(event),
            CGEventGetIntegerValueField(event, kCGKeyboardEventAutorepeat) != 0,
            CGEventGetIntegerValueField(event, kCGEventSourceUserData) == SAYZAP_EVENT_TAG,
        )
    };
    if tagged {
        return event; // our own typing
    }
    let t = now_ms();
    match &st.target {
        Target::Modifier { keycode: kc, bit } => match kind {
            kCGEventFlagsChanged if keycode == *kc => {
                let down = flags & bit != 0;
                if down != st.held {
                    st.held = down;
                    let _ = st.sink.send(if down { KeyInput::Down(t) } else { KeyInput::Up(t) });
                }
            }
            kCGEventFlagsChanged => {
                // Another modifier going down while ours is held means a combo.
                if st.held && flags & (kCGEventFlagMaskControl | kCGEventFlagMaskAlternate | kCGEventFlagMaskShift | kCGEventFlagMaskCommand) != 0 && keycode != *kc {
                    let _ = st.sink.send(KeyInput::Other(t));
                }
            }
            kCGEventKeyDown if !autorepeat => {
                let _ = st.sink.send(if keycode == KC_ESCAPE { KeyInput::Escape(t) } else { KeyInput::Other(t) });
            }
            _ => {}
        },
        Target::Chord { keycode: kc, mods } => match kind {
            kCGEventKeyDown if keycode == *kc && mods_from_flags(flags) == *mods => {
                if !st.held {
                    st.held = true;
                    let _ = st.sink.send(KeyInput::Down(t));
                }
                return std::ptr::null_mut(); // swallow the trigger (and its repeats)
            }
            kCGEventKeyUp if keycode == *kc && st.held => {
                st.held = false;
                let _ = st.sink.send(KeyInput::Up(t));
                return std::ptr::null_mut();
            }
            kCGEventKeyDown if !autorepeat => {
                let _ = st.sink.send(if keycode == KC_ESCAPE { KeyInput::Escape(t) } else { KeyInput::Other(t) });
            }
            _ => {}
        },
    }
    event
}

struct SendPtr(CFRunLoopRef);
unsafe impl Send for SendPtr {}

impl SendPtr {
    /// A method (not a field read) so closures capture the whole `Send` wrapper.
    fn get(&self) -> CFRunLoopRef {
        self.0
    }
}

pub fn watch(spec: &HotkeySpec, sink: Sender<KeyInput>) -> Result<WatchHandle, WatchError> {
    let target = match spec {
        HotkeySpec::Modifier(m) => {
            let (keycode, bit) = modifier_key(*m);
            Target::Modifier { keycode, bit }
        }
        HotkeySpec::Chord { mods, key } => Target::Chord { keycode: keycode(key).ok_or_else(|| WatchError::BadSpec(spec.to_string()))?, mods: *mods },
    };
    if !super::perms::accessibility_trusted() {
        return Err(WatchError::NeedsAccessibility);
    }
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<SendPtr, WatchError>>();
    std::thread::Builder::new()
        .name("hotkey-tap".into())
        .spawn(move || {
            let state = Box::into_raw(Box::new(TapState { target, sink, port: std::ptr::null_mut(), held: false }));
            let mask: u64 = (1 << kCGEventKeyDown) | (1 << kCGEventKeyUp) | (1 << kCGEventFlagsChanged);
            // SAFETY: standard tap setup on this thread's run loop; `state` outlives the loop and
            // is freed after it ends.
            unsafe {
                let port = CGEventTapCreate(kCGSessionEventTap, kCGHeadInsertEventTap, kCGEventTapOptionDefault, mask, callback, state as *mut c_void);
                if port.is_null() {
                    drop(Box::from_raw(state));
                    let _ = ready_tx.send(Err(WatchError::NeedsAccessibility));
                    return;
                }
                (*state).port = port;
                let source = CFMachPortCreateRunLoopSource(std::ptr::null(), port, 0);
                let rl = CFRunLoopGetCurrent();
                CFRunLoopAddSource(rl, source, kCFRunLoopCommonModes);
                CGEventTapEnable(port, true);
                let _ = ready_tx.send(Ok(SendPtr(rl)));
                CFRunLoopRun();
                CGEventTapEnable(port, false);
                CFMachPortInvalidate(port);
                CFRelease(source);
                CFRelease(port);
                drop(Box::from_raw(state));
            }
        })
        .map_err(|e| WatchError::Failed(e.to_string()))?;
    match ready_rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(Ok(rl)) => Ok(WatchHandle::new(move || {
            // SAFETY: CFRunLoopStop is thread-safe; the run loop lives until its thread exits.
            unsafe { CFRunLoopStop(rl.get()) }
        })),
        Ok(Err(e)) => Err(e),
        Err(_) => Err(WatchError::Failed("the key watcher didn't start".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keycodes_cover_common_chords() {
        assert_eq!(keycode(&Key::Space), Some(49));
        assert_eq!(keycode(&Key::Char('v')), Some(9));
        assert_eq!(keycode(&Key::F(13)), Some(105));
        assert_eq!(keycode(&Key::F(24)), None);
        assert_eq!(modifier_key(Modifier::RightAlt).0, 61);
        assert_eq!(mods_from_flags(kCGEventFlagMaskControl | kCGEventFlagMaskAlternate), Mods { ctrl: true, alt: true, shift: false, meta: false });
    }
}
