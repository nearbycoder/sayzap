//! Linux integration: X11 via XInput2/XTest, Wayland via xdg-desktop-portal.

pub mod autostart;
pub mod focus;
pub mod insert;
pub mod keys;
pub mod portal;
pub mod x11;

/// Keysym for a character (X11 / Wayland portals share the encoding).
pub fn keysym_for(c: char) -> u32 {
    match c {
        '\n' => 0xff0d, // Return
        '\t' => 0xff09, // Tab
        '\u{8}' => 0xff08,
        c if (c as u32) >= 0x20 && (c as u32) <= 0x7e => c as u32,
        c if (c as u32) >= 0xa0 && (c as u32) <= 0xff => c as u32,
        c => 0x0100_0000 + c as u32,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn keysyms() {
        assert_eq!(super::keysym_for('a'), 0x61);
        assert_eq!(super::keysym_for('é'), 0xe9);
        assert_eq!(super::keysym_for('€'), 0x0100_20ac);
        assert_eq!(super::keysym_for('\n'), 0xff0d);
    }
}
