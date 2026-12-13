//! xdg-desktop-portal clients for Wayland: GlobalShortcuts (hold-to-talk with press *and* release)
//! and RemoteDesktop (typing into the focused app). Both are user-approved by the desktop, and the
//! RemoteDesktop grant is remembered with a restore token.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use zbus::blocking::{Connection, Proxy};
use zbus::proxy::CacheProperties;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

const DEST: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";

pub struct Portal {
    conn: Connection,
    sender: String,
}

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn token() -> String {
    format!("sayzap_{}_{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed))
}

impl Portal {
    pub fn connect() -> Result<Self, String> {
        let conn = Connection::session().map_err(|e| format!("no D-Bus session: {e}"))?;
        let sender = conn.unique_name().map(|n| n.trim_start_matches(':').replace('.', "_")).ok_or("no D-Bus name")?;
        Ok(Self { conn, sender })
    }

    fn proxy(&self, iface: &'static str) -> Result<Proxy<'static>, String> {
        Proxy::new(&self.conn, DEST, PATH, iface).map_err(|e| e.to_string())
    }

    pub fn version(&self, iface: &'static str) -> Option<u32> {
        self.proxy(iface).ok()?.get_property::<u32>("version").ok()
    }

    /// Calls a portal method that answers through a Request object, and waits for its Response.
    fn request<B>(&self, iface: &'static str, method: &str, tok: &str, body: &B, wait: Duration) -> Result<HashMap<String, OwnedValue>, String>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        let req_path = format!("{PATH}/request/{}/{tok}", self.sender);
        let req = Proxy::new(&self.conn, DEST, req_path, "org.freedesktop.portal.Request").map_err(|e| e.to_string())?;
        let mut responses = req.receive_signal("Response").map_err(|e| e.to_string())?;
        self.proxy(iface)?.call_method(method, body).map_err(|e| format!("{method}: {e}"))?;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Some(msg) = responses.next() {
                let _ = tx.send(msg.body().deserialize::<(u32, HashMap<String, OwnedValue>)>().map_err(|e| e.to_string()));
            }
        });
        match rx.recv_timeout(wait) {
            Ok(Ok((0, results))) => Ok(results),
            Ok(Ok((1, _))) => Err("you declined the request".into()),
            Ok(Ok((code, _))) => Err(format!("the portal refused ({code})")),
            Ok(Err(e)) => Err(e),
            Err(_) => {
                // Close the pending portal request so no orphaned desktop dialog stays behind,
                // then close our D-Bus connection so the SignalIterator helper thread unblocks
                // instead of leaking forever.
                let _ = req.call_method("Close", &());
                let _ = self.conn.clone().close();
                Err("the portal didn't answer in time".into())
            }
        }
    }

    fn create_session(&self, iface: &'static str) -> Result<OwnedObjectPath, String> {
        let tok = token();
        let session_tok = token();
        let mut opts: HashMap<&str, Value> = HashMap::new();
        opts.insert("handle_token", Value::from(tok.as_str()));
        opts.insert("session_handle_token", Value::from(session_tok.as_str()));
        let results = self.request(iface, "CreateSession", &tok, &(opts,), Duration::from_secs(10))?;
        let handle = results.get("session_handle").ok_or("no session handle")?;
        // Some portals answer with a string, some with an object path.
        let s: String = handle.try_clone().ok().and_then(|v| String::try_from(v).ok()).or_else(|| handle.try_clone().ok().and_then(|v| OwnedObjectPath::try_from(v).ok().map(|p| p.to_string()))).ok_or("bad session handle")?;
        OwnedObjectPath::try_from(s).map_err(|e| e.to_string())
    }
}

// ------------------------------------------------------------------ GlobalShortcuts

pub struct Shortcut<'a> {
    pub id: &'a str,
    pub description: &'a str,
    /// XDG shortcut syntax, e.g. "CTRL+ALT+space".
    pub trigger: &'a str,
}

/// Binds shortcuts and calls `on_event(id, pressed)` for Activated/Deactivated until the returned
/// guard is dropped.
pub fn global_shortcuts(shortcuts: &[Shortcut], on_event: impl Fn(&str, bool) + Send + Sync + 'static) -> Result<ShortcutsGuard, String> {
    const IFACE: &str = "org.freedesktop.portal.GlobalShortcuts";
    let portal = Portal::connect()?;
    if portal.version(IFACE).is_none() {
        return Err("this desktop has no GlobalShortcuts portal".into());
    }
    let session = portal.create_session(IFACE)?;
    let tok = token();
    let list: Vec<(&str, HashMap<&str, Value>)> = shortcuts
        .iter()
        .map(|s| {
            let mut m: HashMap<&str, Value> = HashMap::new();
            m.insert("description", Value::from(s.description));
            m.insert("preferred_trigger", Value::from(s.trigger));
            (s.id, m)
        })
        .collect();
    let mut opts: HashMap<&str, Value> = HashMap::new();
    opts.insert("handle_token", Value::from(tok.as_str()));
    let session_path = ObjectPath::try_from(session.as_str()).map_err(|e| e.to_string())?;
    portal.request(IFACE, "BindShortcuts", &tok, &(session_path, list, "", opts), Duration::from_secs(120))?;
    let proxy = portal.proxy(IFACE)?;
    let mut activated = proxy.receive_signal("Activated").map_err(|e| e.to_string())?;
    let mut deactivated = proxy.receive_signal("Deactivated").map_err(|e| e.to_string())?;
    let on_event = std::sync::Arc::new(on_event);
    let session_str = session.to_string();
    let (s1, e1) = (session_str.clone(), on_event.clone());
    std::thread::spawn(move || {
        for msg in activated.by_ref() {
            if let Ok((sess, id, _ts, _opts)) = msg.body().deserialize::<(OwnedObjectPath, String, u64, HashMap<String, OwnedValue>)>() {
                if sess.as_str() == s1 {
                    e1(&id, true);
                }
            }
        }
    });
    let (s2, e2) = (session_str, on_event);
    std::thread::spawn(move || {
        for msg in deactivated.by_ref() {
            if let Ok((sess, id, _ts, _opts)) = msg.body().deserialize::<(OwnedObjectPath, String, u64, HashMap<String, OwnedValue>)>() {
                if sess.as_str() == s2 {
                    e2(&id, false);
                }
            }
        }
    });
    Ok(ShortcutsGuard { _portal: portal, session })
}

pub struct ShortcutsGuard {
    _portal: Portal,
    session: OwnedObjectPath,
}

impl Drop for ShortcutsGuard {
    fn drop(&mut self) {
        if let Ok(p) = Proxy::new(&self._portal.conn, DEST, self.session.clone(), "org.freedesktop.portal.Session") {
            let _ = p.call_method("Close", &());
        }
        // Close the shared D-Bus connection so the Activated/Deactivated SignalIterator threads
        // unblock and exit cleanly instead of leaking across hotkey changes.
        let _ = self._portal.conn.clone().close();
    }
}

// ------------------------------------------------------------------ RemoteDesktop

pub struct RemoteKeyboard {
    _portal: Portal,
    proxy: Proxy<'static>,
    session: OwnedObjectPath,
}

impl RemoteKeyboard {
    /// Starts (or restores) a keyboard-only remote-desktop session. The first time, the desktop
    /// asks the user to allow it; afterwards the restore token skips the dialog.
    pub fn start(restore_token: Option<&str>) -> Result<(Self, Option<String>), String> {
        const IFACE: &str = "org.freedesktop.portal.RemoteDesktop";
        let portal = Portal::connect()?;
        let version = portal.version(IFACE).ok_or("this desktop has no RemoteDesktop portal")?;
        let session = portal.create_session(IFACE)?;
        let session_path = ObjectPath::try_from(session.as_str()).map_err(|e| e.to_string())?;
        let tok = token();
        let mut opts: HashMap<&str, Value> = HashMap::new();
        opts.insert("handle_token", Value::from(tok.as_str()));
        opts.insert("types", Value::from(1u32)); // KEYBOARD
        if version >= 2 {
            opts.insert("persist_mode", Value::from(2u32)); // until revoked
            if let Some(t) = restore_token {
                opts.insert("restore_token", Value::from(t));
            }
        }
        portal.request(IFACE, "SelectDevices", &tok, &(session_path.clone(), opts), Duration::from_secs(10))?;
        let tok = token();
        let mut opts: HashMap<&str, Value> = HashMap::new();
        opts.insert("handle_token", Value::from(tok.as_str()));
        let results = portal.request(IFACE, "Start", &tok, &(session_path, "", opts), Duration::from_secs(180))?;
        let new_token = results.get("restore_token").and_then(|v| v.try_clone().ok()).and_then(|v| String::try_from(v).ok());
        // Reuse a single uncached Proxy across all keystrokes instead of building two per char.
        let proxy = zbus::blocking::proxy::Builder::<Proxy<'static>>::new(&portal.conn)
            .destination(DEST)
            .map_err(|e| e.to_string())?
            .path(PATH)
            .map_err(|e| e.to_string())?
            .interface(IFACE)
            .map_err(|e| e.to_string())?
            .cache_properties(CacheProperties::No)
            .build()
            .map_err(|e| e.to_string())?;
        Ok((Self { _portal: portal, proxy, session }, new_token))
    }

    pub fn keysym(&self, keysym: u32, pressed: bool) -> Result<(), String> {
        let opts: HashMap<&str, Value> = HashMap::new();
        self.proxy
            .call_method("NotifyKeyboardKeysym", &(self.session.as_ref(), opts, keysym as i32, if pressed { 1u32 } else { 0u32 }))
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn type_text(&self, text: &str) -> Result<(), String> {
        let syms: Vec<u32> = text.chars().filter_map(super::keysym_opt).collect();
        for (i, sym) in syms.iter().copied().enumerate() {
            self.keysym(sym, true)?;
            self.keysym(sym, false)?;
            if i + 1 < syms.len() {
                std::thread::sleep(Duration::from_millis(3));
            }
        }
        Ok(())
    }

    pub fn paste(&self, terminal: bool) -> Result<(), String> {
        const CTRL: u32 = 0xffe3;
        const SHIFT: u32 = 0xffe1;
        struct PasteModGuard<'a> {
            kb: &'a RemoteKeyboard,
            ctrl: bool,
            shift: bool,
        }
        impl Drop for PasteModGuard<'_> {
            fn drop(&mut self) {
                if self.shift {
                    let _ = self.kb.keysym(SHIFT, false);
                }
                if self.ctrl {
                    let _ = self.kb.keysym(CTRL, false);
                }
            }
        }
        let mut guard = PasteModGuard { kb: self, ctrl: false, shift: false };
        self.keysym(CTRL, true)?;
        guard.ctrl = true;
        if terminal {
            self.keysym(SHIFT, true)?;
            guard.shift = true;
        }
        self.keysym(0x76, true)?;
        self.keysym(0x76, false)?;
        if terminal {
            guard.shift = false;
            self.keysym(SHIFT, false)?;
        }
        guard.ctrl = false;
        self.keysym(CTRL, false)
    }
}

impl Drop for RemoteKeyboard {
    fn drop(&mut self) {
        if let Ok(p) = Proxy::new(&self._portal.conn, DEST, self.session.clone(), "org.freedesktop.portal.Session") {
            let _ = p.call_method("Close", &());
        }
        let _ = self._portal.conn.clone().close();
    }
}

/// "ctrl+alt+space" → "CTRL+ALT+space" (XDG shortcuts syntax).
pub fn xdg_trigger(spec: &crate::keys::HotkeySpec) -> Option<String> {
    use crate::keys::{HotkeySpec, Key};
    let HotkeySpec::Chord { mods, key } = spec else { return None };
    let mut parts = Vec::new();
    if mods.ctrl {
        parts.push("CTRL".to_string());
    }
    if mods.alt {
        parts.push("ALT".to_string());
    }
    if mods.shift {
        parts.push("SHIFT".to_string());
    }
    if mods.meta {
        parts.push("LOGO".to_string());
    }
    parts.push(match key {
        Key::Space => "space".into(),
        Key::Enter => "Return".into(),
        Key::Tab => "Tab".into(),
        Key::Backquote => "grave".into(),
        Key::F(n) => format!("F{n}"),
        Key::Char(c) => c.to_ascii_lowercase().to_string(),
    });
    Some(parts.join("+"))
}
