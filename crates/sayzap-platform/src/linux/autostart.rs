//! Launch at login via an XDG autostart desktop entry.

use std::path::{Path, PathBuf};

fn entry_path() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(config.join("autostart").join("io.github.nearbycoder.Sayzap.desktop"))
}

/// Escapes an executable path for a quoted `.desktop` `Exec=` argument per the Desktop Entry spec.
fn escape_exec(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('"');
    for c in raw.chars() {
        match c {
            '\\' | '"' | '`' | '$' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn set(enabled: bool, exe: &Path) -> Result<(), String> {
    let path = entry_path().ok_or("no config directory")?;
    if !enabled {
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    // Inside an AppImage the executable lives in a temporary mount; launch the AppImage itself.
    let target = std::env::var_os("APPIMAGE").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| exe.to_path_buf());
    let quoted = escape_exec(&target.display().to_string());
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Sayzap\nComment=On-device dictation\nExec={quoted} --background\nIcon=io.github.nearbycoder.Sayzap\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
    );
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, entry).map_err(|e| e.to_string())
}
