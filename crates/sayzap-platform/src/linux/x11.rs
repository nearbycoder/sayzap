//! X11: event-driven global key watching with XInput2 raw events (no grabs, zero idle polling),
//! typing with XTest, and pipelined active-window queries.

use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};

use crossbeam_channel::Sender;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{
    AtomEnum, CLIENT_MESSAGE_EVENT, ClientMessageData, ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask, Window, WindowClass,
};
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
/// Physical evdev KEY_V (47) + X11 offset (8) = 55; fallback for non-Latin primary layouts.
const PHYSICAL_V_KEYCODE: u8 = 55;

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

fn is_any_modifier_keysym(sym: u32) -> bool {
    matches!(
        sym,
        XK_SHIFT_L | XK_SHIFT_R | XK_CONTROL_L | XK_CONTROL_R | XK_ALT_L | XK_ALT_R | XK_SUPER_L | XK_SUPER_R | XK_ISO_LEVEL3_SHIFT | XK_META_L | XK_META_R
    )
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
        let max = setup.max_keycode;
        if max < min {
            return None;
        }
        let count = (max as u16 - min as u16 + 1).min(255) as u8;
        let reply = conn.get_keyboard_mapping(min, count).ok()?.reply().ok()?;
        let per = reply.keysyms_per_keycode as usize;
        if per == 0 || reply.syms_count_invalid(per) {
            return None;
        }
        Some(Self { min, per, syms: reply.keysyms })
    }

    pub fn keysyms_of(&self, keycode: u8) -> &[u32] {
        let Some(rel) = keycode.checked_sub(self.min) else { return &[] };
        let i = rel as usize * self.per;
        self.syms.get(i..i + self.per).unwrap_or(&[])
    }

    /// (keycode, needs shift) for a keysym on levels 0–1.
    pub fn find(&self, keysym: u32) -> Option<(u8, bool)> {
        if self.per == 0 {
            return None;
        }
        for (i, chunk) in self.syms.chunks(self.per).enumerate() {
            for (level, &s) in chunk.iter().take(2).enumerate() {
                if s == keysym {
                    return Some((self.min.wrapping_add(i as u8), level == 1));
                }
            }
        }
        None
    }

    /// Searches all shift/group levels (useful for finding Latin `'v'` on non-Latin primary layouts).
    pub fn find_any_level(&self, keysym: u32) -> Option<u8> {
        if self.per == 0 {
            return None;
        }
        for (i, chunk) in self.syms.chunks(self.per).enumerate() {
            if chunk.contains(&keysym) {
                return Some(self.min.wrapping_add(i as u8));
            }
        }
        None
    }

    /// A keycode with no symbols, usable for temporary remapping.
    pub fn spare(&self) -> Option<u8> {
        if self.per == 0 || self.syms.len() < self.per {
            return None;
        }
        let n_codes = self.syms.len() / self.per;
        let max = self.min as usize + n_codes - 1;
        (self.min as usize..=max).rev().map(|k| k as u8).find(|&k| self.keysyms_of(k).iter().all(|&s| s == 0))
    }
}

trait ReplyExt {
    fn syms_count_invalid(&self, per: usize) -> bool;
}

impl ReplyExt for x11rb::protocol::xproto::GetKeyboardMappingReply {
    fn syms_count_invalid(&self, per: usize) -> bool {
        self.keysyms.is_empty() || !self.keysyms.len().is_multiple_of(per)
    }
}

pub fn watch(spec: &HotkeySpec, sink: Sender<KeyInput>) -> Result<WatchHandle, WatchError> {
    let (conn, screen) = x11rb::connect(None).map_err(|e| WatchError::Unsupported(format!("no X11 display: {e}")))?;
    conn.xinput_xi_query_version(2, 0)
        .map_err(|e| WatchError::Failed(e.to_string()))?
        .reply()
        .map_err(|_| WatchError::Unsupported("the X server lacks XInput 2".into()))?;
    let mut keymap = Keymap::load(&conn).ok_or_else(|| WatchError::Failed("couldn't read the keymap".into()))?;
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
    // Unmapped 1×1 InputOnly window used solely to receive a ClientMessage wake on Drop so the
    // event loop blocks in `wait_for_event()` with 0 Hz idle CPU usage.
    let wake_win = conn.generate_id().map_err(|e| WatchError::Failed(e.to_string()))?;
    conn.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        wake_win,
        root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_ONLY,
        x11rb::COPY_FROM_PARENT,
        &CreateWindowAux::new(),
    )
    .map_err(|e| WatchError::Failed(e.to_string()))?;
    conn.flush().map_err(|e| WatchError::Failed(e.to_string()))?;

    let conn = Arc::new(conn);
    let stop = Arc::new(AtomicBool::new(false));
    let conn_thread = Arc::clone(&conn);
    let stop_thread = Arc::clone(&stop);
    let join = std::thread::Builder::new()
        .name("hotkey-xi2".into())
        .spawn(move || {
            let mut held = false;
            let mut down = [false; 256];
            while !stop_thread.load(Ordering::Acquire) {
                let event = match conn_thread.wait_for_event() {
                    Ok(e) => e,
                    Err(_) => break,
                };
                if stop_thread.load(Ordering::Acquire) {
                    break;
                }
                match event {
                    Event::ClientMessage(ev) if ev.window == wake_win => break,
                    Event::MappingNotify(_) => {
                        if let Some(km) = Keymap::load(&conn_thread) {
                            keymap = km;
                        }
                    }
                    Event::XinputRawKeyPress(ref e) | Event::XinputRawKeyRelease(ref e) => {
                        let pressed = matches!(event, Event::XinputRawKeyPress(_));
                        let keycode = e.detail as u8;
                        let was = down[keycode as usize];
                        down[keycode as usize] = pressed;
                        let syms = keymap.keysyms_of(keycode);
                        let sym = syms.first().copied().unwrap_or(0);
                        let is_target = syms.iter().take(2).any(|s| targets.contains(s));
                        let mut current = Mods::default();
                        if mods.is_some() {
                            for (kc, &is_down) in down.iter().enumerate() {
                                if !is_down {
                                    continue;
                                }
                                for &s in keymap.keysyms_of(kc as u8).iter().take(2) {
                                    match s {
                                        XK_CONTROL_L | XK_CONTROL_R => current.ctrl = true,
                                        XK_ALT_L | XK_ALT_R | XK_ISO_LEVEL3_SHIFT | XK_META_L => current.alt = true,
                                        XK_SHIFT_L | XK_SHIFT_R => current.shift = true,
                                        XK_SUPER_L | XK_SUPER_R | XK_META_R => current.meta = true,
                                        _ => {}
                                    }
                                }
                            }
                        }
                        if is_target && mods.is_none_or(|m| !pressed || m == current) {
                            if pressed && !held {
                                held = true;
                                let _ = sink.try_send(KeyInput::Down(now_ms()));
                            } else if !pressed && held {
                                held = false;
                                let _ = sink.try_send(KeyInput::Up(now_ms()));
                            }
                        } else if pressed && !was && (mods.is_none() || !is_any_modifier_keysym(sym)) {
                            let t = now_ms();
                            let _ = sink.try_send(if sym == XK_ESCAPE { KeyInput::Escape(t) } else { KeyInput::Other(t) });
                        }
                    }
                    _ => {}
                }
            }
            let _ = conn_thread.destroy_window(wake_win);
            let _ = conn_thread.flush();
        })
        .map_err(|e| WatchError::Failed(e.to_string()))?;

    Ok(WatchHandle::new(move || {
        stop.store(true, Ordering::Release);
        let msg = ClientMessageEvent {
            response_type: CLIENT_MESSAGE_EVENT,
            format: 32,
            sequence: 0,
            window: wake_win,
            type_: AtomEnum::ATOM.into(),
            data: ClientMessageData::from([0u32; 5]),
        };
        let _ = conn.send_event(false, wake_win, EventMask::NO_EVENT, msg);
        let _ = conn.flush();
        let _ = join.join();
    }))
}

struct X11Client {
    conn: RustConnection,
    root: Window,
    active_atom: u32,
    utf8_atom: Option<u32>,
    name_atom: Option<u32>,
    pid_atom: Option<u32>,
}

impl X11Client {
    fn connect() -> Result<Self, String> {
        let (conn, screen) = x11rb::connect(None).map_err(|e| e.to_string())?;
        let root = conn.setup().roots[screen].root;
        // Pipeline all 4 intern_atom requests once per X11 connection instead of every dictation.
        let c_active = conn.intern_atom(false, b"_NET_ACTIVE_WINDOW").map_err(|e| e.to_string())?;
        let c_utf8 = conn.intern_atom(false, b"UTF8_STRING").map_err(|e| e.to_string())?;
        let c_name = conn.intern_atom(false, b"_NET_WM_NAME").map_err(|e| e.to_string())?;
        let c_pid = conn.intern_atom(false, b"_NET_WM_PID").map_err(|e| e.to_string())?;
        let active_atom = c_active.reply().map_err(|e| e.to_string())?.atom;
        let utf8_atom = c_utf8.reply().ok().map(|r| r.atom);
        let name_atom = c_name.reply().ok().map(|r| r.atom);
        let pid_atom = c_pid.reply().ok().map(|r| r.atom);
        Ok(Self { conn, root, active_atom, utf8_atom, name_atom, pid_atom })
    }
}

static X11_CLIENT: Mutex<Option<X11Client>> = Mutex::new(None);

fn with_client<R>(mut f: impl FnMut(&X11Client) -> Result<R, String>) -> Result<R, String> {
    let mut slot = X11_CLIENT.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_none() {
        *slot = Some(X11Client::connect()?);
    }
    match f(slot.as_ref().expect("connected")) {
        Ok(v) => Ok(v),
        Err(_) => {
            // Reconnect once in case the X11 server restarted or dropped our cached socket.
            *slot = None;
            let fresh = X11Client::connect()?;
            let res = f(&fresh);
            if res.is_ok() {
                *slot = Some(fresh);
            }
            res
        }
    }
}

struct XTestGuard<'a> {
    conn: &'a RustConnection,
    root: Window,
    shift_down: Option<u8>,
    remapped: Option<(u8, u8, Vec<u32>)>,
}

impl Drop for XTestGuard<'_> {
    fn drop(&mut self) {
        if let Some(shift) = self.shift_down.take() {
            let _ = self.conn.xtest_fake_input(3, shift, x11rb::CURRENT_TIME, self.root, 0, 0, 0);
            let _ = self.conn.flush();
        }
        if let Some((k, per, original)) = self.remapped.take() {
            std::thread::sleep(std::time::Duration::from_millis(30));
            let _ = self.conn.change_keyboard_mapping(1, k, per, &original);
            let _ = self.conn.flush();
        }
    }
}

/// Types text with XTest, remapping a spare keycode for characters the layout lacks.
/// If `require_layout` is true, returns `Ok(false)` without typing if any character needs remapping.
pub fn type_text_if_ready(text: &str, require_layout: bool) -> Result<bool, String> {
    with_client(|client| {
        let conn = &client.conn;
        let root = client.root;
        let mut keymap = Keymap::load(conn).ok_or("couldn't read the keymap")?;
        if require_layout && !text.chars().filter_map(super::keysym_opt).all(|sym| keymap.find(sym).is_some()) {
            return Ok(false);
        }
        let shift = keymap.find(XK_SHIFT_L).map(|(k, _)| k);
        let spare = keymap.spare();
        let fake = |kind: u8, code: u8| -> Result<(), String> {
            conn.xtest_fake_input(kind, code, x11rb::CURRENT_TIME, root, 0, 0, 0).map_err(|e| e.to_string())?;
            Ok(())
        };
        const PRESS: u8 = 2;
        const RELEASE: u8 = 3;
        const BATCH_CHARS: usize = 16;
        let mut guard = XTestGuard { conn, root, shift_down: None, remapped: None };
        let chars: Vec<u32> = text.chars().filter_map(super::keysym_opt).collect();
        let mut in_batch = 0usize;
        for (idx, sym) in chars.iter().copied().enumerate() {
            let (code, needs_shift, remapped_now) = match keymap.find(sym) {
                Some((code, needs_shift)) => (code, needs_shift, false),
                None => {
                    if in_batch > 0 {
                        conn.flush().map_err(|e| e.to_string())?;
                        in_batch = 0;
                    }
                    let k = spare.ok_or("no spare keycode to type this character")?;
                    if guard.remapped.is_none() {
                        guard.remapped = Some((k, keymap.per as u8, keymap.keysyms_of(k).to_vec()));
                    }
                    let syms = vec![sym; keymap.per];
                    conn.change_keyboard_mapping(1, k, keymap.per as u8, &syms).map_err(|e| e.to_string())?;
                    // A round trip makes sure the server applied the new mapping.
                    conn.get_input_focus().map_err(|e| e.to_string())?.reply().map_err(|e| e.to_string())?;
                    // The client must see the new mapping before the key arrives.
                    std::thread::sleep(std::time::Duration::from_millis(12));
                    let i = (k - keymap.min) as usize * keymap.per;
                    keymap.syms[i..i + keymap.per].copy_from_slice(&syms);
                    (k, false, true)
                }
            };
            if needs_shift && let Some(s) = shift {
                fake(PRESS, s)?;
                guard.shift_down = Some(s);
            }
            fake(PRESS, code)?;
            fake(RELEASE, code)?;
            if let Some(s) = guard.shift_down.take() {
                fake(RELEASE, s)?;
            }
            in_batch += 1;
            if remapped_now || in_batch >= BATCH_CHARS || idx + 1 == chars.len() {
                conn.flush().map_err(|e| e.to_string())?;
                in_batch = 0;
                if idx + 1 < chars.len() {
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
            }
        }
        Ok(true)
    })
}

/// Types text with XTest, remapping a spare keycode for characters the layout lacks.
pub fn type_text(text: &str) -> Result<(), String> {
    let _ = type_text_if_ready(text, false)?;
    Ok(())
}

/// Ctrl+V (or Ctrl+Shift+V for terminals).
pub fn send_paste(terminal: bool) -> Result<(), String> {
    with_client(|client| {
        let conn = &client.conn;
        let root = client.root;
        let keymap = Keymap::load(conn).ok_or("couldn't read the keymap")?;
        let ctrl = keymap.find(XK_CONTROL_L).or_else(|| keymap.find(XK_CONTROL_R)).ok_or("no Control key")?.0;
        let shift = keymap.find(XK_SHIFT_L).or_else(|| keymap.find(XK_SHIFT_R)).map(|k| k.0);
        // Search all keymap levels for Latin 'v', falling back to physical KEY_V so non-Latin primary
        // layouts (Russian, Greek, Arabic, Hebrew) still paste reliably.
        let v = keymap.find(0x76).map(|k| k.0).or_else(|| keymap.find_any_level(0x76)).unwrap_or(PHYSICAL_V_KEYCODE);
        let mut seq = Vec::with_capacity(6);
        seq.push((2u8, ctrl));
        if terminal && let Some(s) = shift {
            seq.push((2, s));
        }
        seq.push((2, v));
        seq.push((3, v));
        if terminal && let Some(s) = shift {
            seq.push((3, s));
        }
        seq.push((3, ctrl));
        for (kind, code) in seq {
            conn.xtest_fake_input(kind, code, x11rb::CURRENT_TIME, root, 0, 0, 0).map_err(|e| e.to_string())?;
        }
        conn.flush().map_err(|e| e.to_string())?;
        Ok(())
    })
}

/// (WM_CLASS class, window title, pid) of the active window using cached atoms & pipelined X11 queries.
pub fn active_window() -> Option<(String, String, Option<u32>)> {
    with_client(|client| {
        let conn = &client.conn;
        let reply = conn
            .get_property(false, client.root, client.active_atom, AtomEnum::WINDOW, 0, 1)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?;
        let Some(win) = reply.value32().and_then(|mut v| v.next()) else {
            return Ok(None);
        };
        if win == 0 {
            return Ok(None);
        }
        // Pipeline the 3 window property queries into one round-trip.
        let c_class = conn.get_property(false, win, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256).map_err(|e| e.to_string())?;
        let c_title = match (client.name_atom, client.utf8_atom) {
            (Some(na), Some(ua)) => conn.get_property(false, win, na, ua, 0, 1024).ok(),
            _ => None,
        };
        let c_win_pid = client.pid_atom.and_then(|pa| conn.get_property(false, win, pa, AtomEnum::CARDINAL, 0, 1).ok());

        let class = c_class.reply().map_err(|e| e.to_string())?;
        let parts: Vec<String> = class.value.split(|&b| b == 0).filter(|s| !s.is_empty()).map(|s| String::from_utf8_lossy(s).into_owned()).collect();
        let class_name = parts.get(1).or(parts.first()).cloned().unwrap_or_default();
        let title = c_title
            .and_then(|c| c.reply().ok())
            .map(|r| String::from_utf8_lossy(&r.value).into_owned())
            .unwrap_or_default();
        let pid = c_win_pid
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().and_then(|mut v| v.next()));
        Ok(Some((class_name, title, pid)))
    })
    .ok()
    .flatten()
}
