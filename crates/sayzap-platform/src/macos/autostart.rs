//! Launch at login via a per-user LaunchAgent.

use std::path::{Path, PathBuf};

const LABEL: &str = "io.github.nearbycoder.sayzap";

fn plist_path() -> Option<PathBuf> {
    Some(std::env::var_os("HOME").map(PathBuf::from)?.join("Library/LaunchAgents").join(format!("{LABEL}.plist")))
}

/// The `.app` bundle containing `exe`, if any.
fn bundle_of(exe: &Path) -> Option<PathBuf> {
    exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf)
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn set(enabled: bool, exe: &Path) -> Result<(), String> {
    let path = plist_path().ok_or("no home directory")?;
    if !enabled {
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    // Launch through the bundle when there is one, so macOS attributes permissions to the app.
    let args: Vec<String> = match bundle_of(exe) {
        Some(bundle) => vec!["/usr/bin/open".into(), "-g".into(), "-a".into(), bundle.display().to_string(), "--args".into(), "--background".into()],
        None => vec![exe.display().to_string(), "--background".into()],
    };
    let args_xml: String = args.iter().map(|a| format!("\t\t<string>{}</string>\n", escape(a))).collect();
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{LABEL}</string>
	<key>ProgramArguments</key>
	<array>
{args_xml}	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>ProcessType</key>
	<string>Interactive</string>
</dict>
</plist>
"#
    );
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, plist).map_err(|e| e.to_string())
}

pub fn is_enabled() -> bool {
    plist_path().is_some_and(|p| p.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_bundle() {
        assert_eq!(bundle_of(Path::new("/Applications/Sayzap.app/Contents/MacOS/sayzap")), Some(PathBuf::from("/Applications/Sayzap.app")));
        assert_eq!(bundle_of(Path::new("/usr/local/bin/sayzap")), None);
    }
}
