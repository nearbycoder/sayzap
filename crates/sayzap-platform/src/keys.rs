//! Hotkey specs ("rightctrl", "ctrl+alt+space") and what key watchers report.

use std::fmt;

/// A key watcher's report, fed into `sayzap_core::hotkey::HoldMachine`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyInput {
    /// The hotkey went down (`ms` is a monotonic timestamp).
    Down(u64),
    Up(u64),
    /// Some other key went down.
    Other(u64),
    /// Escape went down (cancels an in-progress dictation).
    Escape(u64),
}

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum WatchError {
    #[error("Sayzap needs Accessibility permission to watch the hold-to-talk key.")]
    NeedsAccessibility,
    #[error("This desktop can't report global keys to apps ({0}).")]
    Unsupported(String),
    #[error("Unknown hotkey \"{0}\".")]
    BadSpec(String),
    #[error("Couldn't watch the keyboard: {0}")]
    Failed(String),
}

/// Dropping it stops the watcher.
pub struct WatchHandle {
    stop: Option<Box<dyn FnOnce() + Send>>,
}

impl WatchHandle {
    pub fn new(stop: impl FnOnce() + Send + 'static) -> Self {
        Self { stop: Some(Box::new(stop)) }
    }
}

impl Drop for WatchHandle {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Modifier {
    LeftCtrl,
    RightCtrl,
    LeftAlt,
    RightAlt,
    LeftShift,
    RightShift,
    LeftMeta,
    RightMeta,
    Fn,
}

impl Modifier {
    pub fn label(self) -> &'static str {
        let mac = cfg!(target_os = "macos");
        match self {
            Modifier::LeftCtrl => if mac { "Left ⌃ Control" } else { "Left Ctrl" },
            Modifier::RightCtrl => if mac { "Right ⌃ Control" } else { "Right Ctrl" },
            Modifier::LeftAlt => if mac { "Left ⌥ Option" } else { "Left Alt" },
            Modifier::RightAlt => if mac { "Right ⌥ Option" } else { "Right Alt" },
            Modifier::LeftShift => "Left Shift",
            Modifier::RightShift => "Right Shift",
            Modifier::LeftMeta => if mac { "Left ⌘ Command" } else if cfg!(windows) { "Left Windows" } else { "Left Super" },
            Modifier::RightMeta => if mac { "Right ⌘ Command" } else if cfg!(windows) { "Right Windows" } else { "Right Super" },
            Modifier::Fn => "Fn / 🌐",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// ⌘ on macOS, Windows/Super elsewhere.
    pub meta: bool,
}

/// The non-modifier key of a chord.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Char(char),
    Space,
    F(u8),
    Enter,
    Tab,
    Backquote,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum HotkeySpec {
    /// Hold a modifier on its own.
    Modifier(Modifier),
    Chord { mods: Mods, key: Key },
}

impl HotkeySpec {
    pub fn parse(spec: &str) -> Result<Self, WatchError> {
        let s = spec.trim().to_lowercase().replace(' ', "");
        let single = match s.as_str() {
            "rightctrl" | "rctrl" | "rightcontrol" => Some(Modifier::RightCtrl),
            "leftctrl" | "lctrl" | "leftcontrol" => Some(Modifier::LeftCtrl),
            "rightalt" | "ralt" | "rightoption" | "roption" | "altgr" => Some(Modifier::RightAlt),
            "leftalt" | "lalt" | "leftoption" | "loption" => Some(Modifier::LeftAlt),
            "rightshift" | "rshift" => Some(Modifier::RightShift),
            "leftshift" | "lshift" => Some(Modifier::LeftShift),
            "rightcmd" | "rightcommand" | "rightmeta" | "rightsuper" | "rightwin" => Some(Modifier::RightMeta),
            "leftcmd" | "leftcommand" | "leftmeta" | "leftsuper" | "leftwin" => Some(Modifier::LeftMeta),
            "fn" | "globe" => Some(Modifier::Fn),
            _ => None,
        };
        if let Some(m) = single {
            return Ok(HotkeySpec::Modifier(m));
        }
        let mut mods = Mods::default();
        let mut key = None;
        for part in s.split('+').filter(|p| !p.is_empty()) {
            let set_key = |slot: &mut Option<Key>, k: Key| -> Result<(), WatchError> {
                if slot.is_some() {
                    return Err(WatchError::BadSpec(spec.into()));
                }
                *slot = Some(k);
                Ok(())
            };
            match part {
                "ctrl" | "control" => mods.ctrl = true,
                "alt" | "option" | "opt" => mods.alt = true,
                "shift" => mods.shift = true,
                "cmd" | "command" | "meta" | "super" | "win" | "logo" => mods.meta = true,
                "space" => set_key(&mut key, Key::Space)?,
                "enter" | "return" => set_key(&mut key, Key::Enter)?,
                "tab" => set_key(&mut key, Key::Tab)?,
                "`" | "backquote" | "grave" => set_key(&mut key, Key::Backquote)?,
                f if f.starts_with('f') && f.len() > 1 && f[1..].chars().all(|c| c.is_ascii_digit()) => {
                    let n: u8 = f[1..].parse().map_err(|_| WatchError::BadSpec(spec.into()))?;
                    if !(1..=24).contains(&n) {
                        return Err(WatchError::BadSpec(spec.into()));
                    }
                    set_key(&mut key, Key::F(n))?;
                }
                c if c.chars().count() == 1 && c.chars().all(|c| c.is_ascii_alphanumeric()) => {
                    set_key(&mut key, Key::Char(c.chars().next().unwrap()))?;
                }
                _ => return Err(WatchError::BadSpec(spec.into())),
            }
        }
        let key = key.ok_or_else(|| WatchError::BadSpec(spec.into()))?;
        let has_mod = mods.ctrl || mods.alt || mods.meta;
        if !has_mod && !matches!(key, Key::F(_)) {
            // A global plain letter or Space would eat that key in every app.
            return Err(WatchError::BadSpec(spec.into()));
        }
        Ok(HotkeySpec::Chord { mods, key })
    }

    pub fn is_modifier(&self) -> bool {
        matches!(self, HotkeySpec::Modifier(_))
    }

    /// The string Rune's global-shortcut parser takes (chords only).
    pub fn rune_accelerator(&self) -> Option<String> {
        let HotkeySpec::Chord { mods, key } = self else { return None };
        let mut parts = Vec::new();
        if mods.ctrl {
            parts.push("ctrl".to_string());
        }
        if mods.alt {
            parts.push("alt".to_string());
        }
        if mods.shift {
            parts.push("shift".to_string());
        }
        if mods.meta {
            parts.push("super".to_string());
        }
        parts.push(match key {
            Key::Char(c) => c.to_string(),
            Key::Space => "space".into(),
            Key::F(n) => format!("f{n}"),
            Key::Enter => "enter".into(),
            Key::Tab => "tab".into(),
            Key::Backquote => "backquote".into(),
        });
        Some(parts.join("+"))
    }
}

impl fmt::Display for HotkeySpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HotkeySpec::Modifier(m) => write!(f, "{}", m.label()),
            HotkeySpec::Chord { mods, key } => {
                let mac = cfg!(target_os = "macos");
                let mut s = String::new();
                if mac {
                    if mods.ctrl {
                        s.push('⌃');
                    }
                    if mods.alt {
                        s.push('⌥');
                    }
                    if mods.shift {
                        s.push('⇧');
                    }
                    if mods.meta {
                        s.push('⌘');
                    }
                } else {
                    for (on, name) in [(mods.ctrl, "Ctrl+"), (mods.alt, "Alt+"), (mods.shift, "Shift+"), (mods.meta, if cfg!(windows) { "Win+" } else { "Super+" })] {
                        if on {
                            s.push_str(name);
                        }
                    }
                }
                let k = match key {
                    Key::Char(c) => c.to_ascii_uppercase().to_string(),
                    Key::Space => "Space".into(),
                    Key::F(n) => format!("F{n}"),
                    Key::Enter => if mac { "↩".into() } else { "Enter".into() },
                    Key::Tab => if mac { "⇥".into() } else { "Tab".into() },
                    Key::Backquote => "`".into(),
                };
                s.push_str(&k);
                write!(f, "{s}")
            }
        }
    }
}

/// Monotonic milliseconds for key timestamps.
pub fn now_ms() -> u64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_modifiers_and_chords() {
        assert_eq!(HotkeySpec::parse("rightctrl").unwrap(), HotkeySpec::Modifier(Modifier::RightCtrl));
        assert_eq!(HotkeySpec::parse("Right Option").unwrap(), HotkeySpec::Modifier(Modifier::RightAlt));
        assert_eq!(HotkeySpec::parse("fn").unwrap(), HotkeySpec::Modifier(Modifier::Fn));
        let c = HotkeySpec::parse("ctrl+alt+space").unwrap();
        assert_eq!(c, HotkeySpec::Chord { mods: Mods { ctrl: true, alt: true, ..Default::default() }, key: Key::Space });
        assert_eq!(c.rune_accelerator().as_deref(), Some("ctrl+alt+space"));
        assert_eq!(HotkeySpec::parse("cmd+shift+d").unwrap().rune_accelerator().as_deref(), Some("shift+super+d"));
        assert_eq!(HotkeySpec::parse("f13").unwrap(), HotkeySpec::Chord { mods: Mods::default(), key: Key::F(13) });
    }

    #[test]
    fn refuses_keys_that_would_eat_typing() {
        assert!(HotkeySpec::parse("space").is_err());
        assert!(HotkeySpec::parse("shift+a").is_err());
        assert!(HotkeySpec::parse("ctrl+banana").is_err());
        assert!(HotkeySpec::parse("f99").is_err());
        assert!(HotkeySpec::parse("").is_err());
    }

    #[test]
    fn labels() {
        let chord = HotkeySpec::parse("ctrl+alt+space").unwrap().to_string();
        if cfg!(target_os = "macos") {
            assert_eq!(chord, "⌃⌥Space");
        } else {
            assert_eq!(chord, "Ctrl+Alt+Space");
        }
        assert!(HotkeySpec::parse("rightctrl").unwrap().to_string().contains("Right"));
    }
}
