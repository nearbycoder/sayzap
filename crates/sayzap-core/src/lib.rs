//! Sayzap's platform-independent core. Everything here is plain Rust with unit tests; the UI,
//! audio, hotkeys and text insertion live in `sayzap-platform` and the app crate.

#![forbid(unsafe_code)]

use std::sync::atomic::{AtomicU64, Ordering};

pub mod cleanup;
pub mod engine;
pub mod history;
pub mod hotkey;
pub mod models;
pub mod paths;
pub mod prompts;
pub mod settings;
pub mod styles;
pub mod updates;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Website and download links.
pub const SITE_URL: &str = "https://nearbycoder.github.io/sayzap-site";
pub const SOURCE_URL: &str = "https://github.com/nearbycoder/sayzap";
pub const RELEASES_REPO: &str = "nearbycoder/sayzap";

/// Case-insensitive substring check where `needle_lower` is already lowercase.
/// Uses a zero-allocation ASCII fast path when both strings are ASCII.
pub(crate) fn contains_ignore_case(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle_lower.is_ascii() {
        let hb = haystack.as_bytes();
        let nb = needle_lower.as_bytes();
        if nb.len() > hb.len() {
            return false;
        }
        return hb.windows(nb.len()).any(|w| w.eq_ignore_ascii_case(nb));
    }
    haystack.to_lowercase().contains(needle_lower)
}

/// Case-insensitive substring check for an arbitrary-case `needle`.
/// Uses a zero-allocation ASCII fast path when both strings are ASCII.
/// Case-insensitive substring check matching any ASCII or Unicode text without allocating.
pub fn contains_ignore_case_any(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle.is_ascii() {
        let hb = haystack.as_bytes();
        let nb = needle.as_bytes();
        if nb.len() > hb.len() {
            return false;
        }
        return hb.windows(nb.len()).any(|w| w.eq_ignore_ascii_case(nb));
    }
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

/// Writes `bytes` to `path` atomically (unique temp file in the same directory, then rename).
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let dir = path.parent().unwrap_or_else(|| std::path::Path::new("."));
    std::fs::create_dir_all(dir)?;
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(
        ".{}.tmp-{}-{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
        std::process::id(),
        seq,
    ));
    let write_res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}
