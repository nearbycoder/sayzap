//! X11: global key watching with XInput2 raw events (no grabs, so the key still works normally),
//! typing with XTest, and the active window's class/title.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crossbeam_channel::Sender;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, Window};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

use crate::keys::{HotkeySpec, Key, KeyInput, Modifier, Mods, WatchError, WatchHandle, now_ms};

const XK_ESCAPE: u32 = 0xff1b;
const XK_SHIFT_L: u32 = 0xffe1;
const XK_SHIFT_R: u32 = 0xffe2;
const XK_CONTROL_L: u32 = 0xffe3;
const XK_CONTROL_R: u32 = 0xffe4;
const XK_ALT_L: u32 = 0xffe9;
const XK_ALT_R: u32 = 0xffea;
const XK_SUPER_L: u32 = 0xffeb;
const XK_SUPER_R: u32 = 0xffec;
const XK_ISO_LEVEL3_SHIFT: u32 = 0xfe03; // AltGr on many layouts
const XK_META_L: u32 = 0xffe7;
const XK_META_R: u32 = 0xffe8;

fn modifier_keysyms(m: Modifier) -> &'static [u32] {
    match m {
        Modifier::RightCtrl => &[XK_CONTROL_R],
        Modifier::LeftCtrl => &[XK_CONTROL_L],
        Modifier::RightAlt => &[XK_ALT_R, XK_ISO_LEVEL3_SHIFT],
        Modifier::LeftAlt => &[XK_ALT_L, XK_META_L],
        Modifier::RightShift => &[XK_SHIFT_R],
        Modifier::LeftShift => &[XK_SHIFT_L],
        Modifier::RightMeta => &[XK_SUPER_R, XK_META_R],
        Modifier::LeftMeta => &[XK_SUPER_L],
        Modifier::Fn => &[],
    }
}

fn key_keysym(key: &Key) -> Option<u32> {
    Some(match key {
        Key::Space => 0x20,
        Key::Enter => 0xff0d,
        Key::Tab => 0xff09,
        Key::Backquote => 0x60,
        Key::F(n) if (1..=24).contains(n) => 0xffbe + (*n as u32 - 1),
        Key::Char(c) => c.to_ascii_lowercase() as u32,
        _ => return None,
    })
}

/// keycode → keysyms (all levels) and keysym → (keycode, level).
pub struct Keymap {
    pub min: u8,
    pub per: usize,
    pub syms: Vec<u32>,
}

impl Keymap {
    pub fn load(conn: &RustConnection) -> Option<Self> {
        let setup = conn.setup();
        let min = setup.min_keycode;
        let count = setup.max_keycode - min + 1;
        let reply = conn.get_keyboard_mapping(min, count).ok()?.reply().ok()?;
        Some(Self { min, per: reply.keysyms_per_keycode as usize, syms: reply.keysyms })
    }

    pub fn keysyms_of(&self, keycode: u8) -> &[u32] {
        let i = (keycode.saturating_sub(self.min)) as usize * self.per;
        self.syms.get(i..i + self.per).unwrap_or(&[])
    }

    /// (keycode, needs shift) for a keysym on levels 0–1.
    pub fn find(&self, keysym: u32) -> Option<(u8, bool)> {
        for (i, chunk) in self.syms.chunks(self.per.max(1)).enumerate() {
            for (level, &s) in chunk.iter().take(2).enumerate() {
                if s == keysym {
                    return Some((self.min + i as u8, level == 1));
                }
            }
        }
        None
    }

    /// A keycode with no symbols, usable for temporary remapping.
    pub fn spare(&self) -> Option<u8> {
        let max = self.min as usize + self.syms.len() / self.per.max(1) - 1;
        (self.min as usize..=max).rev().map(|k| k as u8).find(|&k| self.keysyms_of(k).iter().all(|&s| s == 0))
    }
}

pub fn watch(spec: &HotkeySpec, sink: Sender<KeyInput>) -> Result<WatchHandle, WatchError> {
    let (conn, screen) = x11rb::connect(None).map_err(|e| WatchError::Unsupported(format!("no X11 display: {e}")))?;
    conn.xinput_xi_query_version(2, 0)
        .map_err(|e| WatchError::Failed(e.to_string()))?
        .reply()
        .map_err(|_| WatchError::Unsupported("the X server lacks XInput 2".into()))?;
    let keymap = Keymap::load(&conn).ok_or_else(|| WatchError::Failed("couldn't read the keymap".into()))?;
    let (targets, mods): (Vec<u32>, Option<Mods>) = match spec {
        HotkeySpec::Modifier(m) => {
            let syms = modifier_keysyms(*m);
            if syms.is_empty() {
                return Err(WatchError::Unsupported("Linux doesn't report the Fn key to apps".into()));
            }
            (syms.to_vec(), None)
        }
        HotkeySpec::Chord { mods, key } => (vec![key_keysym(key).ok_or_else(|| WatchError::BadSpec(spec.to_string()))?], Some(*mods)),
    };
    let root = conn.setup().roots[screen].root;
    let mask = xinput::XIEventMask::RAW_KEY_PRESS | xinput::XIEventMask::RAW_KEY_RELEASE;
    conn.xinput_xi_select_events(root, &[xinput::EventMask { deviceid: xinput::Device::ALL_MASTER.into(), mask: vec![mask] }])
        .map_err(|e| WatchError::Failed(e.to_string()))?;
    conn.flush().map_err(|e| WatchError::Failed(e.to_string()))?;
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    std::thread::Builder::new()
        .name("hotkey-xi2".into())
        .spawn(move || {
            let mut held = false;
            let mut down: HashMap<u32, bool> = HashMap::new();
            while !stop_thread.load(Ordering::Relaxed) {
                let event = match conn.poll_for_event() {
                    Ok(Some(e)) => e,
                    Ok(None) => {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                        continue;
                    }
                    Err(_) => break,
                };
                let (keycode, pressed) = match event {
                    Event::XinputRawKeyPress(e) => (e.detail, true),
                    Event::XinputRawKeyRelease(e) => (e.detail, false),
                    _ => continue,
                };
                let syms = keymap.keysyms_of(keycode as u8);
                let sym = syms.first().copied().unwrap_or(0);
                let was = down.insert(sym, pressed).unwrap_or(false);
                let t = now_ms();
                let is_target = syms.iter().take(2).any(|s| targets.contains(s));
                let current = Mods {
                    ctrl: *down.get(&XK_CONTROL_L).unwrap_or(&false) || *down.get(&XK_CONTROL_R).unwrap_or(&false),
                    alt: *down.get(&XK_ALT_L).unwrap_or(&false) || *down.get(&XK_ALT_R).unwrap_or(&false),
                    shift: *down.get(&XK_SHIFT_L).unwrap_or(&false) || *down.get(&XK_SHIFT_R).unwrap_or(&false),
                    meta: *down.get(&XK_SUPER_L).unwrap_or(&false) || *down.get(&XK_SUPER_R).unwrap_or(&false),
                };
                if is_target && mods.is_none_or(|m| !pressed || m == current) {
                    if pressed && !held {
                        held = true;
                        let _ = sink.send(KeyInput::Down(t));
                    } else if !pressed && held {
                        held = false;
                        let _ = sink.send(KeyInput::Up(t));
                    }
                } else if pressed && !was {
                    let _ = sink.send(if sym == XK_ESCAPE { KeyInput::Escape(t) } else { KeyInput::Other(t) });
                }
            }
        })
        .map_err(|e| WatchError::Failed(e.to_string()))?;
    Ok(WatchHandle::new(move || stop.store(true, Ordering::Relaxed)))
}

/// Types text with XTest, remapping a spare keycode for characters the layout lacks.
pub fn type_text(text: &str) -> Result<(), String> {
    let (conn, screen) = x11rb::connect(None).map_err(|e| e.to_string())?;
    let root = conn.setup().roots[screen].root;
    let mut keymap = Keymap::load(&conn).ok_or("couldn't read the keymap")?;
    let shift = keymap.find(XK_SHIFT_L).map(|(k, _)| k);
    let spare = keymap.spare();
    let fake = |kind: u8, code: u8| -> Result<(), String> {
        conn.xtest_fake_input(kind, code, x11rb::CURRENT_TIME, root, 0, 0, 0).map_err(|e| e.to_string())?;
        Ok(())
    };
    const PRESS: u8 = 2;
    const RELEASE: u8 = 3;
    let mut remapped: Option<(u8, Vec<u32>)> = None;
    for c in text.chars() {
        let sym = super::keysym_for(c);
        let (code, needs_shift) = match keymap.find(sym) {
            Some(found) => found,
            None => {
                let k = spare.ok_or("no spare keycode to type this character")?;
                if remapped.is_none() {
                    remapped = Some((k, keymap.keysyms_of(k).to_vec()));
                }
                let mut syms = vec![sym; keymap.per.max(1)];
                syms.truncate(keymap.per.max(1));
                conn.change_keyboard_mapping(1, k, keymap.per as u8, &syms).map_err(|e| e.to_string())?;
                // A round trip makes sure the server applied the new mapping.
                conn.get_input_focus().map_err(|e| e.to_string())?.reply().map_err(|e| e.to_string())?;
                // The client must see the new mapping before the key arrives.
                std::thread::sleep(std::time::Duration::from_millis(12));
                let i = (k - keymap.min) as usize * keymap.per;
                keymap.syms[i..i + keymap.per].copy_from_slice(&syms);
                (k, false)
            }
        };
        if needs_shift {
            if let Some(s) = shift {
                fake(PRESS, s)?;
            }
        }
        fake(PRESS, code)?;
        fake(RELEASE, code)?;
        if needs_shift {
            if let Some(s) = shift {
                fake(RELEASE, s)?;
            }
        }
        conn.flush().map_err(|e| e.to_string())?;
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    if let Some((k, original)) = remapped {
        std::thread::sleep(std::time::Duration::from_millis(30));
        let _ = conn.change_keyboard_mapping(1, k, keymap.per as u8, &original);
        let _ = conn.flush();
    }
    Ok(())
}

/// Ctrl+V (or Ctrl+Shift+V for terminals).
pub fn send_paste(terminal: bool) -> Result<(), String> {
    let (conn, screen) = x11rb::connect(None).map_err(|e| e.to_string())?;
    let root = conn.setup().roots[screen].root;
    let keymap = Keymap::load(&conn).ok_or("couldn't read the keymap")?;
    let ctrl = keymap.find(XK_CONTROL_L).ok_or("no Control key")?.0;
    let shift = keymap.find(XK_SHIFT_L).map(|k| k.0);
    let v = keymap.find(0x76).ok_or("no V key")?.0;
    let mut seq = vec![(2u8, ctrl)];
    if terminal {
        if let Some(s) = shift {
            seq.push((2, s));
        }
    }
    seq.push((2, v));
    seq.push((3, v));
    if terminal {
        if let Some(s) = shift {
            seq.push((3, s));
        }
    }
    seq.push((3, ctrl));
    for (kind, code) in seq {
        conn.xtest_fake_input(kind, code, x11rb::CURRENT_TIME, root, 0, 0, 0).map_err(|e| e.to_string())?;
    }
    conn.flush().map_err(|e| e.to_string())?;
    Ok(())
}

/// Whether every character can be typed with the current layout (no remapping needed).
pub fn typeable(text: &str) -> bool {
    let Ok((conn, _)) = x11rb::connect(None) else { return false };
    let Some(keymap) = Keymap::load(&conn) else { return false };
    text.chars().all(|c| keymap.find(super::keysym_for(c)).is_some())
}

fn atom(conn: &RustConnection, name: &str) -> Option<u32> {
    conn.intern_atom(false, name.as_bytes()).ok()?.reply().ok().map(|r| r.atom)
}

/// (WM_CLASS class, window title, pid) of the active window.
pub fn active_window() -> Option<(String, String, Option<u32>)> {
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots[screen].root;
    let active_atom = atom(&conn, "_NET_ACTIVE_WINDOW")?;
    let reply = conn.get_property(false, root, active_atom, AtomEnum::WINDOW, 0, 1).ok()?.reply().ok()?;
    let win: Window = reply.value32()?.next()?;
    if win == 0 {
        return None;
    }
    let class = conn.get_property(false, win, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256).ok()?.reply().ok()?;
    let parts: Vec<String> = class.value.split(|&b| b == 0).filter(|s| !s.is_empty()).map(|s| String::from_utf8_lossy(s).into_owned()).collect();
    let class_name = parts.get(1).or(parts.first()).cloned().unwrap_or_default();
    let utf8 = atom(&conn, "UTF8_STRING")?;
    let name_atom = atom(&conn, "_NET_WM_NAME")?;
    let title = conn
        .get_property(false, win, name_atom, utf8, 0, 1024)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|r| String::from_utf8_lossy(&r.value).into_owned())
        .unwrap_or_default();
    let pid_atom = atom(&conn, "_NET_WM_PID")?;
    let pid = conn.get_property(false, win, pid_atom, AtomEnum::CARDINAL, 0, 1).ok().and_then(|c| c.reply().ok()).and_then(|r| r.value32().and_then(|mut v| v.next()));
    Some((class_name, title, pid))
}
