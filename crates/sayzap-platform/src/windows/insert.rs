//! Typing (SendInput with KEYEVENTF_UNICODE) and pasting with full clipboard restore on Windows.

use std::time::Duration;

use sayzap_core::settings::InsertMethod;
use sayzap_core::styles::AppInfo;
use windows_sys::Win32::Foundation::{CloseHandle, GlobalFree, HANDLE};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, VK_CONTROL};

use super::{SAYZAP_EXTRA_INFO, wide};
use crate::{InsertError, Inserted};

const CF_UNICODETEXT: u32 = 13;
const VK_V: u16 = 0x56;
/// Formats whose handles aren't HGLOBAL memory (bitmaps, metafiles, palettes, owner-display);
/// they can't be copied byte-for-byte, and CF_DIB/CF_DIBV5 carry the same images anyway.
const NON_GLOBAL: &[u32] = &[2, 3, 9, 14, 0x0080, 0x0082, 0x0083, 0x008E];

const PREFER_PASTE: &[&str] = &["mstsc.exe", "vmware", "virtualbox", "citrix", "anydesk", "teamviewer", "parsec"];

pub fn insert(text: &str, method: &InsertMethod, restore: bool, app: Option<&AppInfo>) -> Result<Inserted, InsertError> {
    if let Some(a) = app {
        if a.pid.is_some_and(|pid| is_elevated(pid) && !is_elevated(std::process::id())) {
            let _ = set_clipboard_text(text);
            return Err(InsertError::Elevated);
        }
    }
    let prefers_paste = app.is_some_and(|a| {
        let id = a.id.to_lowercase();
        PREFER_PASTE.iter().any(|p| id.contains(p))
    });
    let paste = match method {
        InsertMethod::Paste => true,
        InsertMethod::Type => false,
        InsertMethod::Auto => prefers_paste || text.contains('\n') || text.chars().count() > 400,
    };
    if paste {
        paste_text(text, restore)?;
        Ok(Inserted::Pasted)
    } else {
        type_text(text)?;
        Ok(Inserted::Typed)
    }
}

fn key(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: SAYZAP_EXTRA_INFO } },
    }
}

fn send(inputs: &[INPUT]) -> Result<(), InsertError> {
    if inputs.is_empty() {
        return Ok(());
    }
    // SAFETY: a slice of fully initialized INPUT structs with the right element size.
    let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        return Err(InsertError::Failed("Windows blocked the keystrokes (is another app holding the keyboard?)".into()));
    }
    Ok(())
}

pub fn type_text(text: &str) -> Result<(), InsertError> {
    let units: Vec<u16> = text.encode_utf16().filter(|&u| u != '\r' as u16).collect();
    for chunk in units.chunks(64) {
        let mut inputs = Vec::with_capacity(chunk.len() * 2);
        for &u in chunk {
            inputs.push(key(0, u, KEYEVENTF_UNICODE));
            inputs.push(key(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
        send(&inputs)?;
        std::thread::sleep(Duration::from_millis(4));
    }
    Ok(())
}

struct ClipboardGuard;

impl ClipboardGuard {
    fn open() -> Result<Self, String> {
        for _ in 0..20 {
            // SAFETY: opening with no owner window is allowed.
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                return Ok(Self);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        Err("another app is holding the clipboard".into())
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        // SAFETY: we opened it.
        unsafe { CloseClipboard() };
    }
}

type Snapshot = Vec<(u32, Vec<u8>)>;

fn snapshot() -> Snapshot {
    let Ok(_g) = ClipboardGuard::open() else { return Vec::new() };
    let mut out = Vec::new();
    let mut fmt = 0u32;
    loop {
        // SAFETY: enumerating formats of the clipboard we have open; handles are only read.
        unsafe {
            fmt = EnumClipboardFormats(fmt);
            if fmt == 0 {
                break;
            }
            if NON_GLOBAL.contains(&fmt) {
                continue;
            }
            let h = GetClipboardData(fmt);
            if h.is_null() {
                continue;
            }
            let size = GlobalSize(h);
            let p = GlobalLock(h) as *const u8;
            if p.is_null() || size == 0 || size > 64 * 1024 * 1024 {
                if !p.is_null() {
                    GlobalUnlock(h);
                }
                continue;
            }
            out.push((fmt, std::slice::from_raw_parts(p, size).to_vec()));
            GlobalUnlock(h);
        }
    }
    out
}

fn put_global(fmt: u32, bytes: &[u8]) -> bool {
    // SAFETY: allocate, fill and hand over a movable global block; freed only if SetClipboardData fails.
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
        if h.is_null() {
            return false;
        }
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            GlobalFree(h);
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        GlobalUnlock(h);
        if SetClipboardData(fmt, h as HANDLE).is_null() {
            GlobalFree(h);
            return false;
        }
        true
    }
}

fn restore_snapshot(snap: &Snapshot) {
    let Ok(_g) = ClipboardGuard::open() else { return };
    // SAFETY: clipboard is open.
    unsafe { EmptyClipboard() };
    for (fmt, bytes) in snap {
        put_global(*fmt, bytes);
    }
}

fn text_bytes(text: &str) -> Vec<u8> {
    let w: Vec<u16> = text.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain(std::iter::once(0)).collect();
    w.iter().flat_map(|u| u.to_le_bytes()).collect()
}

/// Sets the text and asks Windows not to record it in clipboard history or cloud sync.
fn put_transient(text: &str) -> Result<u32, String> {
    let _g = ClipboardGuard::open()?;
    // SAFETY: clipboard is open; format names are NUL-terminated wide strings.
    unsafe {
        EmptyClipboard();
        if !put_global(CF_UNICODETEXT, &text_bytes(text)) {
            return Err("couldn't set the clipboard".into());
        }
        for name in ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"] {
            let fmt = RegisterClipboardFormatW(wide(name).as_ptr());
            if fmt != 0 {
                put_global(fmt, &0u32.to_le_bytes());
            }
        }
    }
    drop(_g);
    // SAFETY: no preconditions.
    Ok(unsafe { GetClipboardSequenceNumber() })
}

pub fn paste_text(text: &str, restore: bool) -> Result<(), InsertError> {
    let saved = restore.then(snapshot);
    let ours = put_transient(text).map_err(InsertError::Failed)?;
    std::thread::sleep(Duration::from_millis(25));
    send(&[key(VK_CONTROL, 0, 0), key(VK_V, 0, 0), key(VK_V, 0, KEYEVENTF_KEYUP), key(VK_CONTROL, 0, KEYEVENTF_KEYUP)])?;
    if let Some(saved) = saved {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(600));
            // SAFETY: no preconditions.
            if unsafe { GetClipboardSequenceNumber() } == ours {
                restore_snapshot(&saved);
            }
        });
    }
    Ok(())
}

pub fn set_clipboard_text(text: &str) -> Result<(), String> {
    let _g = ClipboardGuard::open()?;
    // SAFETY: clipboard is open.
    unsafe { EmptyClipboard() };
    if put_global(CF_UNICODETEXT, &text_bytes(text)) { Ok(()) } else { Err("couldn't set the clipboard".into()) }
}

fn is_elevated(pid: u32) -> bool {
    // SAFETY: query-only process/token handles, closed before returning.
    unsafe {
        let process = if pid == std::process::id() { GetCurrentProcess() } else { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if process.is_null() {
            // Can't even query it: elevated processes deny that to non-elevated ones.
            return pid != std::process::id();
        }
        let mut token: HANDLE = std::ptr::null_mut();
        let mut elevated = false;
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) != 0 {
            let mut info = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut len = 0u32;
            if GetTokenInformation(token, TokenElevation, &mut info as *mut _ as *mut _, std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut len) != 0 {
                elevated = info.TokenIsElevated != 0;
            }
            CloseHandle(token);
        }
        if pid != std::process::id() {
            CloseHandle(process);
        }
        elevated
    }
}
