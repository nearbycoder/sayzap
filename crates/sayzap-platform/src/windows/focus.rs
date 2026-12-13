//! The foreground window's process and title (resolving hosted UWP/MSIX child windows behind
//! `ApplicationFrameHost.exe`).

use sayzap_core::styles::AppInfo;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetClassNameW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId};

fn process_image_name(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    // SAFETY: query-only process handle closed before returning; correctly sized output buffer.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let exe = if QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) != 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        };
        CloseHandle(process);
        exe
    }
}

struct ChildSearch {
    host_pid: u32,
    core_pid: u32,
    fallback_pid: u32,
}

unsafe extern "system" fn find_uwp_child(child: HWND, lparam: LPARAM) -> i32 {
    // SAFETY: `lparam` points to the stack-allocated `ChildSearch` alive for `EnumChildWindows`.
    let ctx = unsafe { &mut *(lparam as *mut ChildSearch) };
    let mut pid = 0u32;
    // SAFETY: valid child HWND from EnumChildWindows.
    unsafe { GetWindowThreadProcessId(child, &mut pid) };
    if pid != 0 && pid != ctx.host_pid {
        let mut class = [0u16; 64];
        // SAFETY: valid child HWND and stack buffer.
        let n = unsafe { GetClassNameW(child, class.as_mut_ptr(), class.len() as i32) };
        if n > 0 {
            let name = String::from_utf16_lossy(&class[..n as usize]);
            if name == "Windows.UI.Core.CoreWindow" {
                ctx.core_pid = pid;
                return 0; // found the real UWP/MSIX app window; stop enumerating
            }
        }
        if ctx.fallback_pid == 0 {
            ctx.fallback_pid = pid;
        }
    }
    1
}

pub fn focused_app() -> Option<AppInfo> {
    // SAFETY: read-only queries with correctly sized buffers; all handles are closed.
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
        let mut exe = process_image_name(pid);
        let mut file = std::path::Path::new(&exe).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        if file.eq_ignore_ascii_case("ApplicationFrameHost.exe") && pid != 0 {
            let mut search = ChildSearch { host_pid: pid, core_pid: 0, fallback_pid: 0 };
            EnumChildWindows(hwnd, Some(find_uwp_child), &raw mut search as LPARAM);
            let child_pid = if search.core_pid != 0 { search.core_pid } else { search.fallback_pid };
            if child_pid != 0 {
                let child_exe = process_image_name(child_pid);
                if !child_exe.is_empty() {
                    pid = child_pid;
                    exe = child_exe;
                    file = std::path::Path::new(&exe).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                }
            }
        }
        let name = std::path::Path::new(&file).file_stem().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        Some(AppInfo { id: file, name, window_title, pid: (pid != 0).then_some(pid) })
    }
}
