//! Launch at login via HKCU\Software\Microsoft\Windows\CurrentVersion\Run.

use std::path::Path;

use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW};

use super::wide;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "Sayzap";

pub fn set(enabled: bool, exe: &Path) -> Result<(), String> {
    // SAFETY: registry calls with NUL-terminated wide strings; the key is closed.
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(RUN).as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        ) != 0
        {
            return Err("couldn't open the Run registry key".into());
        }
        let name = wide(NAME);
        let rc = if enabled {
            let value = wide(&format!("\"{}\" --background", exe.display()));
            RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, value.as_ptr() as *const u8, (value.len() * 2) as u32)
        } else {
            let rc = RegDeleteValueW(key, name.as_ptr());
            if rc == 2 { 0 } else { rc } // ERROR_FILE_NOT_FOUND: already off
        };
        RegCloseKey(key);
        if rc != 0 { Err(format!("registry error {rc}")) } else { Ok(()) }
    }
}
