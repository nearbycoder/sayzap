//! Hold-to-talk key watching with a CGEventTap.
//!
//! An *active* tap (kCGEventTapOptionDefault) needs only the Accessibility permission Sayzap
//! already asks for (a listen-only tap would need Input Monitoring too), and lets a chord's
//! trigger key be swallowed so it doesn't also type into the app.

#![allow(non_upper_case_globals)]

use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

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

const MOD_MASK: u64 = kCGEventFlagMaskControl
    | kCGEventFlagMaskAlternate
    | kCGEventFlagMaskShift
    | kCGEventFlagMaskCommand
    | NX_DEVICELCTLKEYMASK
    | NX_DEVICERCTLKEYMASK
    | NX_DEVICELALTKEYMASK
    | NX_DEVICERALTKEYMASK
    | NX_DEVICELSHIFTKEYMASK
    | NX_DEVICERSHIFTKEYMASK
    | NX_DEVICELCMDKEYMASK
    | NX_DEVICERCMDKEYMASK;

struct TapState {
    target: Target,
    sink: Sender<KeyInput>,
    port: CFMachPortRef,
    held: bool,
    prev_flags: u64,
}

unsafe extern "C" fn callback(_proxy: CGEventTapProxy, kind: u32, event: CGEventRef, user_info: *mut c_void) -> CGEventRef {
    // SAFETY: `user_info` is the TapState boxed for the tap's lifetime; the tap runs on one thread.
    let st = unsafe { &mut *(user_info as *mut TapState) };
    if kind == kCGEventTapDisabledByTimeout || kind == kCGEventTapDisabledByUserInput {
        // SAFETY: re-enabling our own live tap and querying live HID modifier flags.
        unsafe { CGEventTapEnable(st.port, true) };
        if st.held {
            let still_down = match &st.target {
                Target::Modifier { bit, .. } => unsafe { CGEventSourceFlagsState(kCGEventSourceStateHIDSystemState) & *bit != 0 },
                Target::Chord { .. } => false,
            };
            if !still_down {
                st.held = false;
                let _ = st.sink.try_send(KeyInput::Up(now_ms()));
            }
        }
        return event;
    }
    // SAFETY: `event` is a live CGEvent for the duration of the callback.
    let tagged = unsafe { CGEventGetIntegerValueField(event, kCGEventSourceUserData) == SAYZAP_EVENT_TAG };
    if tagged {
        return event; // our own typing
    }
    // SAFETY: `event` is a live CGEvent for the duration of the callback.
    let (keycode, flags) = unsafe { (CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode), CGEventGetFlags(event)) };
    match &st.target {
        Target::Modifier { keycode: kc, bit } => match kind {
            kCGEventFlagsChanged => {
                let prev = st.prev_flags;
                st.prev_flags = flags;
                if keycode == *kc {
                    let down = flags & bit != 0;
                    if down != st.held {
                        st.held = down;
                        let t = now_ms();
                        let _ = st.sink.try_send(if down { KeyInput::Down(t) } else { KeyInput::Up(t) });
                    }
                } else if st.held {
                    // Only treat another modifier *going down* (0 -> 1 transition on any non-target
                    // generic or device-specific modifier bit) as a combo; this also catches
                    // pressing the opposite-side key of the same modifier (e.g. LeftOption while
                    // RightOption is held).
                    let newly_pressed = (flags & !prev) & (MOD_MASK & !*bit);
                    if newly_pressed != 0 {
                        let _ = st.sink.try_send(KeyInput::Other(now_ms()));
                    }
                }
            }
            kCGEventKeyDown => {
                // SAFETY: `event` is a live CGEvent.
                let autorepeat = unsafe { CGEventGetIntegerValueField(event, kCGKeyboardEventAutorepeat) != 0 };
                if !autorepeat {
                    let t = now_ms();
                    let _ = st.sink.try_send(if keycode == KC_ESCAPE { KeyInput::Escape(t) } else { KeyInput::Other(t) });
                }
            }
            _ => {}
        },
        Target::Chord { keycode: kc, mods } => match kind {
            kCGEventKeyDown if keycode == *kc && mods_from_flags(flags) == *mods => {
                if !st.held {
                    st.held = true;
                    let _ = st.sink.try_send(KeyInput::Down(now_ms()));
                }
                return std::ptr::null_mut(); // swallow the trigger (and its repeats)
            }
            kCGEventKeyUp if keycode == *kc && st.held => {
                st.held = false;
                let _ = st.sink.try_send(KeyInput::Up(now_ms()));
                return std::ptr::null_mut();
            }
            kCGEventKeyDown => {
                // SAFETY: `event` is a live CGEvent.
                let autorepeat = unsafe { CGEventGetIntegerValueField(event, kCGKeyboardEventAutorepeat) != 0 };
                if !autorepeat {
                    let t = now_ms();
                    let _ = st.sink.try_send(if keycode == KC_ESCAPE { KeyInput::Escape(t) } else { KeyInput::Other(t) });
                }
            }
            _ => {}
        },
    }
    event
}

struct RetainedRunLoop(CFRunLoopRef);
// SAFETY: `CFRunLoopStop` and `CFRelease` are thread-safe on a retained `CFRunLoopRef`.
unsafe impl Send for RetainedRunLoop {}

impl RetainedRunLoop {
    fn get(&self) -> CFRunLoopRef {
        self.0
    }
}

impl Drop for RetainedRunLoop {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: we own one `CFRetain` reference.
            unsafe { CFRelease(self.0 as CFTypeRef) };
        }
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
    let stopped = Arc::new(AtomicBool::new(false));
    let exited = Arc::new(AtomicBool::new(false));
    let stopped_thread = Arc::clone(&stopped);
    let exited_thread = Arc::clone(&exited);
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<RetainedRunLoop, WatchError>>();
    let join = std::thread::Builder::new()
        .name("hotkey-tap".into())
        .spawn(move || {
            // Subscribe only to the event types this target inspects, cutting OS-wide Mach IPC
            // wakeups roughly in half during normal typing.
            let mask: u64 = match target {
                Target::Modifier { .. } => (1 << kCGEventKeyDown) | (1 << kCGEventFlagsChanged),
                Target::Chord { .. } => (1 << kCGEventKeyDown) | (1 << kCGEventKeyUp),
            };
            let state = Box::into_raw(Box::new(TapState { target, sink, port: std::ptr::null_mut(), held: false, prev_flags: 0 }));
            // SAFETY: standard tap setup on this thread's run loop; `state` outlives the loop and
            // is freed after it ends.
            unsafe {
                let port = CGEventTapCreate(kCGSessionEventTap, kCGHeadInsertEventTap, kCGEventTapOptionDefault, mask, callback, state as *mut c_void);
                if port.is_null() {
                    drop(Box::from_raw(state));
                    exited_thread.store(true, Ordering::Release);
                    let _ = ready_tx.send(Err(WatchError::NeedsAccessibility));
                    return;
                }
                (*state).port = port;
                let source = CFMachPortCreateRunLoopSource(std::ptr::null(), port, 0);
                if source.is_null() {
                    CFMachPortInvalidate(port);
                    CFRelease(port);
                    drop(Box::from_raw(state));
                    exited_thread.store(true, Ordering::Release);
                    let _ = ready_tx.send(Err(WatchError::Failed("couldn't create run-loop source".into())));
                    return;
                }
                let rl = CFRunLoopGetCurrent();
                CFRunLoopAddSource(rl, source, kCFRunLoopCommonModes);
                CGEventTapEnable(port, true);
                CFRetain(rl as CFTypeRef);
                if ready_tx.send(Ok(RetainedRunLoop(rl))).is_ok() && !stopped_thread.load(Ordering::Acquire) {
                    CFRunLoopRun();
                }
                exited_thread.store(true, Ordering::Release);
                CGEventTapEnable(port, false);
                CFRunLoopRemoveSource(rl, source, kCFRunLoopCommonModes);
                CFMachPortInvalidate(port);
                CFRelease(source);
                CFRelease(port);
                drop(Box::from_raw(state));
            }
        })
        .map_err(|e| WatchError::Failed(e.to_string()))?;
    match ready_rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(Ok(rl)) => Ok(WatchHandle::new(move || {
            stopped.store(true, Ordering::Release);
            // Retry `CFRunLoopStop` if Drop ran in the microsecond before `CFRunLoopRun()` entered.
            for _ in 0..200 {
                // SAFETY: `rl` is retained until `RetainedRunLoop` drops after `join()`.
                unsafe { CFRunLoopStop(rl.get()) };
                if exited.load(Ordering::Acquire) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            let _ = join.join();
            drop(rl);
        })),
        Ok(Err(e)) => {
            let _ = join.join();
            Err(e)
        }
        Err(_) => {
            stopped.store(true, Ordering::Release);
            Err(WatchError::Failed("the key watcher didn't start".into()))
        }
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
