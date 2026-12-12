//! The foreground window's process and title.

use sayzap_core::styles::AppInfo;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId};

pub fn focused_app() -> Option<AppInfo> {
    // SAFETY: read-only queries with correctly sized buffers; the process handle is closed.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let mut title = [0u16; 512];
        let n = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
        let window_title = String::from_utf16_lossy(&title[..n.max(0) as usize]);
        let mut exe = String::new();
        if pid != 0 {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if !process.is_null() {
                let mut buf = [0u16; 1024];
                let mut len = buf.len() as u32;
                if QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) != 0 {
                    exe = String::from_utf16_lossy(&buf[..len as usize]);
                }
                CloseHandle(process);
            }
        }
        let file = std::path::Path::new(&exe).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let name = std::path::Path::new(&file).file_stem().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        Some(AppInfo { id: file, name, window_title, pid: (pid != 0).then_some(pid) })
    }
}
