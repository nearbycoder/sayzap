//! Typing (SendInput with KEYEVENTF_UNICODE) and pasting with full clipboard restore on Windows.

use std::sync::{Condvar, Mutex, Once, OnceLock};
use std::time::{Duration, Instant};

use sayzap_core::settings::InsertMethod;
use sayzap_core::styles::AppInfo;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, GetLastError, GlobalFree, HANDLE};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GMEM_ZEROINIT, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, VK_CONTROL, VK_RETURN};

use super::{SAYZAP_EXTRA_INFO, wide};
use crate::{InsertError, Inserted};

const CF_UNICODETEXT: u32 = 13;
const VK_V: u16 = 0x56;
const MAX_FORMAT_BYTES: usize = 16 * 1024 * 1024;
const MAX_SNAPSHOT_BYTES: usize = 48 * 1024 * 1024;

/// Formats whose handles aren't HGLOBAL memory (bitmaps, metafiles, palettes, owner-display,
/// private and GDI object ranges); they can't be copied with GlobalLock/GlobalSize, and
/// CF_DIB/CF_DIBV5 carry the same images anyway.
fn is_non_global_format(fmt: u32) -> bool {
    matches!(fmt, 2 | 3 | 9 | 14 | 0x0080 | 0x0082 | 0x0083 | 0x0084 | 0x008E | 0x0200..=0x03FF)
}

const PREFER_PASTE: &[&str] = &["mstsc.exe", "vmware", "virtualbox", "citrix", "anydesk", "teamviewer", "parsec"];

pub fn insert(text: &str, method: &InsertMethod, restore: bool, app: Option<&AppInfo>) -> Result<Inserted, InsertError> {
    if !self_is_elevated()
        && let Some(a) = app
        && a.pid.is_some_and(is_other_elevated)
    {
        let _ = set_clipboard_text(text);
        return Err(InsertError::Elevated);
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
    let mut stack = [key(0, 0, 0); 128];
    let mut i = 0;
    while i < units.len() {
        let mut end = (i + 64).min(units.len());
        // Never split a UTF-16 surrogate pair across SendInput batches.
        if end < units.len() && (0xD800..0xDC00).contains(&units[end - 1]) {
            end -= 1;
        }
        let mut n = 0usize;
        for &u in &units[i..end] {
            if u == '\n' as u16 {
                stack[n] = key(VK_RETURN, 0, 0);
                stack[n + 1] = key(VK_RETURN, 0, KEYEVENTF_KEYUP);
            } else {
                stack[n] = key(0, u, KEYEVENTF_UNICODE);
                stack[n + 1] = key(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
            }
            n += 2;
        }
        send(&stack[..n])?;
        i = end;
        if i < units.len() {
            std::thread::sleep(Duration::from_millis(4));
        }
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

struct PendingRestore {
    ours: u32,
    saved: Snapshot,
    deadline: Option<Instant>,
}

struct RestoreWorker {
    state: Mutex<Option<PendingRestore>>,
    cv: Condvar,
}

static RESTORE: RestoreWorker = RestoreWorker { state: Mutex::new(None), cv: Condvar::new() };
static RESTORE_THREAD: Once = Once::new();

fn ensure_restore_thread() {
    RESTORE_THREAD.call_once(|| {
        let _ = std::thread::Builder::new().name("clip-restore".into()).spawn(|| {
            let mut guard = RESTORE.state.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                let Some(deadline) = guard.as_ref().and_then(|p| p.deadline) else {
                    guard = RESTORE.cv.wait(guard).unwrap_or_else(|e| e.into_inner());
                    continue;
                };
                let now = Instant::now();
                if now < deadline {
                    let (g, _) = RESTORE.cv.wait_timeout(guard, deadline - now).unwrap_or_else(|e| e.into_inner());
                    guard = g;
                    continue;
                }
                let entry = guard.take().unwrap();
                // Release `RESTORE.state` BEFORE calling `OpenClipboard` to prevent any AB-BA
                // lock-order inversion with `paste_text` holding the Win32 clipboard lock.
                drop(guard);
                // SAFETY: no preconditions.
                if unsafe { GetClipboardSequenceNumber() } == entry.ours {
                    restore_snapshot(&entry.saved);
                }
                guard = RESTORE.state.lock().unwrap_or_else(|e| e.into_inner());
            }
        });
    });
}

fn transient_formats() -> &'static [u32; 3] {
    static FMTS: OnceLock<[u32; 3]> = OnceLock::new();
    FMTS.get_or_init(|| {
        // SAFETY: NUL-terminated wide format names registered once per process.
        unsafe {
            [
                RegisterClipboardFormatW(wide("ExcludeClipboardContentFromMonitorProcessing").as_ptr()),
                RegisterClipboardFormatW(wide("CanIncludeInClipboardHistory").as_ptr()),
                RegisterClipboardFormatW(wide("CanUploadToCloudClipboard").as_ptr()),
            ]
        }
    })
}

/// Snapshots the currently open clipboard (caller holds `ClipboardGuard`).
fn snapshot_open(_g: &ClipboardGuard) -> Snapshot {
    let mut out = Vec::new();
    let mut total_bytes = 0usize;
    let mut fmt = 0u32;
    loop {
        // SAFETY: enumerating formats of the clipboard we have open; handles are only read.
        unsafe {
            fmt = EnumClipboardFormats(fmt);
            if fmt == 0 {
                break;
            }
            if is_non_global_format(fmt) {
                continue;
            }
            let h = GetClipboardData(fmt);
            if h.is_null() {
                continue;
            }
            let size = GlobalSize(h);
            if size == 0 || size > MAX_FORMAT_BYTES || total_bytes.saturating_add(size) > MAX_SNAPSHOT_BYTES {
                continue;
            }
            let p = GlobalLock(h) as *const u8;
            if p.is_null() {
                continue;
            }
            out.push((fmt, std::slice::from_raw_parts(p, size).to_vec()));
            total_bytes += size;
            GlobalUnlock(h);
        }
    }
    out
}

fn put_global(fmt: u32, bytes: &[u8]) -> bool {
    // SAFETY: allocate, fill and hand over a movable zero-initialized global block; freed only if
    // SetClipboardData fails.
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len().max(1));
        if h.is_null() {
            return false;
        }
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            GlobalFree(h);
            return false;
        }
        if !bytes.is_empty() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        }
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

/// Encodes `text` as NUL-terminated UTF-16LE with `\r\n` line endings in a single buffer.
fn text_bytes(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity((text.len() + 1) * 2);
    let mut prev_cr = false;
    let mut buf = [0u16; 2];
    for c in text.chars() {
        if c == '\r' {
            bytes.extend_from_slice(&('\r' as u16).to_le_bytes());
            bytes.extend_from_slice(&('\n' as u16).to_le_bytes());
            prev_cr = true;
            continue;
        }
        if c == '\n' {
            if !prev_cr {
                bytes.extend_from_slice(&('\r' as u16).to_le_bytes());
                bytes.extend_from_slice(&('\n' as u16).to_le_bytes());
            }
            prev_cr = false;
            continue;
        }
        prev_cr = false;
        for &mut u in c.encode_utf16(&mut buf) {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&0u16.to_le_bytes());
    bytes
}

/// Sets the text on an already-open clipboard and asks Windows not to record it in clipboard
/// history or cloud sync.
fn put_transient_open(_g: &ClipboardGuard, text: &str) -> Result<(), String> {
    // SAFETY: clipboard is open.
    unsafe {
        EmptyClipboard();
        if !put_global(CF_UNICODETEXT, &text_bytes(text)) {
            return Err("couldn't set the clipboard".into());
        }
        for &fmt in transient_formats() {
            if fmt != 0 {
                put_global(fmt, &0u32.to_le_bytes());
            }
        }
    }
    Ok(())
}

pub fn paste_text(text: &str, restore: bool) -> Result<(), InsertError> {
    if restore {
        ensure_restore_thread();
    }
    let should_schedule = {
        let guard = ClipboardGuard::open().map_err(InsertError::Failed)?;
        // SAFETY: no preconditions.
        let seq_before = unsafe { GetClipboardSequenceNumber() };
        let mut pending = RESTORE.state.lock().unwrap_or_else(|e| e.into_inner());
        let saved = if restore {
            match pending.take() {
                Some(prev) if seq_before == prev.ours => Some(prev.saved),
                _ => Some(snapshot_open(&guard)),
            }
        } else {
            *pending = None;
            None
        };
        put_transient_open(&guard, text).map_err(InsertError::Failed)?;
        // Query the sequence number BEFORE releasing the clipboard lock to eliminate any race window.
        // SAFETY: no preconditions.
        let ours = unsafe { GetClipboardSequenceNumber() };
        drop(guard);
        if let Some(saved) = saved {
            *pending = Some(PendingRestore { ours, saved, deadline: None });
            true
        } else {
            false
        }
    };
    std::thread::sleep(Duration::from_millis(25));
    let send_res = send(&[key(VK_CONTROL, 0, 0), key(VK_V, 0, 0), key(VK_V, 0, KEYEVENTF_KEYUP), key(VK_CONTROL, 0, KEYEVENTF_KEYUP)]);
    if should_schedule {
        let mut pending = RESTORE.state.lock().unwrap_or_else(|e| e.into_inner());
        if send_res.is_ok() {
            if let Some(entry) = pending.as_mut() {
                entry.deadline = Some(Instant::now() + Duration::from_millis(600));
                RESTORE.cv.notify_one();
            }
        } else if let Some(entry) = pending.take() {
            // SendInput failed: restore immediately (releasing mutex first) so we neither leak the
            // snapshot nor leave the user's clipboard overwritten.
            drop(pending);
            // SAFETY: no preconditions.
            if unsafe { GetClipboardSequenceNumber() } == entry.ours {
                restore_snapshot(&entry.saved);
            }
        }
    }
    send_res
}

pub fn set_clipboard_text(text: &str) -> Result<(), String> {
    let _g = ClipboardGuard::open()?;
    // SAFETY: clipboard is open.
    unsafe { EmptyClipboard() };
    if put_global(CF_UNICODETEXT, &text_bytes(text)) { Ok(()) } else { Err("couldn't set the clipboard".into()) }
}

fn self_is_elevated() -> bool {
    static ELEVATED: OnceLock<bool> = OnceLock::new();
    *ELEVATED.get_or_init(|| {
        // SAFETY: query-only token handle for current process, closed before returning.
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            let mut elevated = false;
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) != 0 {
                let mut info = TOKEN_ELEVATION { TokenIsElevated: 0 };
                let mut len = 0u32;
                if GetTokenInformation(token, TokenElevation, &mut info as *mut _ as *mut _, std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut len) != 0 {
                    elevated = info.TokenIsElevated != 0;
                }
                CloseHandle(token);
            }
            elevated
        }
    })
}

fn is_other_elevated(pid: u32) -> bool {
    if pid == 0 || pid == std::process::id() {
        return false;
    }
    // SAFETY: query-only process/token handles, closed before returning.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            // Only treat ERROR_ACCESS_DENIED as elevated; an exited process returns ERROR_INVALID_PARAMETER.
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        let mut token: HANDLE = std::ptr::null_mut();
        let elevated = if OpenProcessToken(process, TOKEN_QUERY, &mut token) != 0 {
            let mut info = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut len = 0u32;
            let e = GetTokenInformation(token, TokenElevation, &mut info as *mut _ as *mut _, std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut len) != 0
                && info.TokenIsElevated != 0;
            CloseHandle(token);
            e
        } else {
            // On Windows 10/11 OpenProcess often succeeds on elevated targets while OpenProcessToken
            // fails with ERROR_ACCESS_DENIED.
            GetLastError() == ERROR_ACCESS_DENIED
        };
        CloseHandle(process);
        elevated
    }
}
