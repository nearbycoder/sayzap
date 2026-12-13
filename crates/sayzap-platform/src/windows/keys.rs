//! Hold-to-talk with a low-level keyboard hook (WH_KEYBOARD_LL). No permission is needed; the
//! hook runs on its own thread with a message loop, keeps its state in a lock-free `thread_local!`
//! and only forwards non-blocking events to a channel (Windows removes hooks that take too long).

use std::cell::RefCell;

use crossbeam_channel::Sender;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetWindowsHookExW, TranslateMessage,
    UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::keys::{HotkeySpec, Key, KeyInput, Modifier, Mods, WatchError, WatchHandle, now_ms};

const VK_ESCAPE: u32 = 0x1B;
const VK_LSHIFT: u32 = 0xA0;
const VK_RSHIFT: u32 = 0xA1;
const VK_LCONTROL: u32 = 0xA2;
const VK_RCONTROL: u32 = 0xA3;
const VK_LMENU: u32 = 0xA4;
const VK_RMENU: u32 = 0xA5;
const VK_LWIN: u32 = 0x5B;
const VK_RWIN: u32 = 0x5C;

fn vk_for_modifier(m: Modifier) -> Option<u32> {
    Some(match m {
        Modifier::RightCtrl => VK_RCONTROL,
        Modifier::LeftCtrl => VK_LCONTROL,
        Modifier::RightAlt => VK_RMENU,
        Modifier::LeftAlt => VK_LMENU,
        Modifier::RightShift => VK_RSHIFT,
        Modifier::LeftShift => VK_LSHIFT,
        Modifier::RightMeta => VK_RWIN,
        Modifier::LeftMeta => VK_LWIN,
        Modifier::Fn => return None, // handled in keyboard firmware; never reported
    })
}

fn vk_for_key(key: &Key) -> Option<u32> {
    Some(match key {
        Key::Space => 0x20,
        Key::Enter => 0x0D,
        Key::Tab => 0x09,
        Key::Backquote => 0xC0,
        Key::F(n) if (1..=24).contains(n) => 0x70 + (*n as u32 - 1),
        Key::Char(c) if c.is_ascii_alphanumeric() => c.to_ascii_uppercase() as u32,
        _ => return None,
    })
}

#[derive(Clone, Copy)]
enum Target {
    Modifier(u32),
    Chord { vk: u32, mods: Mods },
}

struct HookState {
    target: Target,
    sink: Sender<KeyInput>,
    held: bool,
    down: [bool; 256],
}

// `WH_KEYBOARD_LL` callbacks execute exclusively on the thread that installed the hook and runs
// its Win32 message loop, so thread-local storage avoids a global Mutex on every OS keystroke.
thread_local! {
    static STATE: RefCell<Option<HookState>> = const { RefCell::new(None) };
}

fn key_is_down(vk: u32) -> bool {
    // SAFETY: plain read-only Win32 key-state query; high bit indicates currently pressed.
    unsafe { (GetAsyncKeyState(vk as i32) as u16) & 0x8000 != 0 }
}

/// Derives active modifier state from the hook's local `down` array with zero syscalls per keystroke.
fn live_mods(down: &[bool; 256]) -> Mods {
    Mods {
        ctrl: down[VK_LCONTROL as usize] || down[VK_RCONTROL as usize],
        alt: down[VK_LMENU as usize] || down[VK_RMENU as usize],
        shift: down[VK_LSHIFT as usize] || down[VK_RSHIFT as usize],
        meta: down[VK_LWIN as usize] || down[VK_RWIN as usize],
    }
}

fn seed_modifier_state(down: &mut [bool; 256]) {
    for vk in [VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN] {
        down[vk as usize] = key_is_down(vk);
    }
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: for WH_KEYBOARD_LL, lparam points at a KBDLLHOOKSTRUCT.
        let kb = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        // Ignore Sayzap's own synthetic input, plus Windows' synthetic AltGr VK_LCONTROL
        // (scanCode 0x21D, bit 0x200 set) injected before VK_RMENU on European layouts so
        // RightAlt/LeftCtrl hotkeys work cleanly without false cancellations or triggers.
        let ours = kb.dwExtraInfo == super::SAYZAP_EXTRA_INFO;
        let synthetic_altgr_ctrl = kb.vkCode == VK_LCONTROL && (kb.scanCode & 0x200) != 0;
        let msg = wparam as u32;
        let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        if !ours && !synthetic_altgr_ctrl && (is_down || is_up) {
            let swallow = STATE.with(|cell| {
                let Ok(mut guard) = cell.try_borrow_mut() else { return false };
                let Some(st) = guard.as_mut() else { return false };
                let vk = kb.vkCode as usize & 0xFF;
                let was_down = st.down[vk];
                st.down[vk] = is_down;
                match st.target {
                    Target::Modifier(target) => {
                        if kb.vkCode == target {
                            if is_down && !st.held {
                                st.held = true;
                                let _ = st.sink.try_send(KeyInput::Down(now_ms()));
                            } else if is_up && st.held {
                                st.held = false;
                                let _ = st.sink.try_send(KeyInput::Up(now_ms()));
                            }
                        } else if is_down && !was_down {
                            let t = now_ms();
                            let _ = st.sink.try_send(if kb.vkCode == VK_ESCAPE { KeyInput::Escape(t) } else { KeyInput::Other(t) });
                        }
                        false
                    }
                    Target::Chord { vk: target, mods } => {
                        if kb.vkCode == target && is_down && live_mods(&st.down) == mods {
                            if !st.held {
                                st.held = true;
                                let _ = st.sink.try_send(KeyInput::Down(now_ms()));
                            }
                            true
                        } else if kb.vkCode == target && is_up && st.held {
                            st.held = false;
                            let _ = st.sink.try_send(KeyInput::Up(now_ms()));
                            true
                        } else {
                            if is_down && !was_down && !matches!(kb.vkCode, VK_LCONTROL | VK_RCONTROL | VK_LMENU | VK_RMENU | VK_LSHIFT | VK_RSHIFT | VK_LWIN | VK_RWIN) {
                                let t = now_ms();
                                let _ = st.sink.try_send(if kb.vkCode == VK_ESCAPE { KeyInput::Escape(t) } else { KeyInput::Other(t) });
                            }
                            false
                        }
                    }
                }
            });
            if swallow {
                return 1;
            }
        }
    }
    // SAFETY: passing the event on, as every hook must.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

pub fn watch(spec: &HotkeySpec, sink: Sender<KeyInput>) -> Result<WatchHandle, WatchError> {
    let target = match spec {
        HotkeySpec::Modifier(m) => Target::Modifier(vk_for_modifier(*m).ok_or_else(|| WatchError::Unsupported("Windows doesn't report the Fn key to apps".into()))?),
        HotkeySpec::Chord { mods, key } => Target::Chord { vk: vk_for_key(key).ok_or_else(|| WatchError::BadSpec(spec.to_string()))?, mods: *mods },
    };
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<u32, String>>();
    let join = std::thread::Builder::new()
        .name("hotkey-hook".into())
        .spawn(move || {
            let mut down = [false; 256];
            seed_modifier_state(&mut down);
            STATE.with(|cell| {
                *cell.borrow_mut() = Some(HookState { target, sink, held: false, down });
            });
            // SAFETY: standard LL hook + message loop on this thread; unhooked before it ends.
            unsafe {
                // Force creation of this thread's Win32 message queue *before* signalling readiness
                // so `PostThreadMessageW(tid, WM_QUIT, ...)` can never race and fail silently.
                let mut msg: MSG = std::mem::zeroed();
                PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
                let hmod = GetModuleHandleW(std::ptr::null());
                let hhook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), hmod, 0);
                if hhook.is_null() {
                    STATE.with(|cell| *cell.borrow_mut() = None);
                    let _ = ready_tx.send(Err("SetWindowsHookExW failed".into()));
                    return;
                }
                let tid = GetCurrentThreadId();
                if ready_tx.send(Ok(tid)).is_ok() {
                    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                UnhookWindowsHookEx(hhook);
            }
            STATE.with(|cell| *cell.borrow_mut() = None);
        })
        .map_err(|e| WatchError::Failed(e.to_string()))?;
    match ready_rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(Ok(tid)) => Ok(WatchHandle::new(move || {
            // SAFETY: posting WM_QUIT to the hook thread's queue ends its loop.
            unsafe { PostThreadMessageW(tid, WM_QUIT, 0, 0) };
            let _ = join.join();
        })),
        Ok(Err(e)) => {
            let _ = join.join();
            Err(WatchError::Failed(e))
        }
        Err(_) => Err(WatchError::Failed("the keyboard hook didn't start".into())),
    }
}
