//! Windows integration.

pub mod autostart;
pub mod focus;
pub mod insert;
pub mod keys;

/// Tags input Sayzap injects so its own keyboard hook ignores it ("SZAP").
pub const SAYZAP_EXTRA_INFO: usize = 0x535A_4150;

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
