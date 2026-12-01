//! Sayzap's platform-independent core. Everything here is plain Rust with unit tests; the UI,
//! audio, hotkeys and text insertion live in `sayzap-platform` and the app crate.

#![forbid(unsafe_code)]

pub mod cleanup;
pub mod engine;
pub mod history;
pub mod hotkey;
pub mod licensing;
pub mod models;
pub mod paths;
pub mod prompts;
pub mod settings;
pub mod styles;
pub mod updates;

/// The product's major version: license keys for this major (or later) unlock it.
pub const APP_MAJOR: u8 = 1;
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Where Buy and download links point.
pub const SITE_URL: &str = "https://nearbycoder.github.io/sayzap-site";
pub const BUY_URL: &str = "https://nearbycoder.github.io/sayzap-site/buy/";
pub const RECOVER_URL: &str = "https://nearbycoder.github.io/sayzap-site/recover/";
pub const RELEASES_REPO: &str = "nearbycoder/sayzap-site";

/// Writes `bytes` to `path` atomically (temp file in the same directory, then rename).
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or_else(|| std::path::Path::new("."));
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(
        ".{}.tmp-{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
        std::process::id()
    ));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}
