//! Windows integration test: types and pastes into a real Win32 multi-line EDIT control, then
//! reads the control's text back. Run with `cargo test -p sayzap-platform --test insert_windows -- --ignored`.
#![cfg(windows)]

use std::time::{Duration, Instant};

use sayzap_core::settings::InsertMethod;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_KEYUP, SetFocus, VK_MENU, keybd_event};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // The Alt tap that lets the test take the foreground would otherwise open the window menu,
    // a modal loop inside DispatchMessage that never returns to the test.
    if msg == WM_SYSCOMMAND && (w & 0xFFF0) == SC_KEYMENU as usize {
        return 0;
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

fn pump_for(d: Duration) {
    let end = Instant::now() + d;
    while Instant::now() < end {
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn edit_text(edit: HWND) -> String {
    let mut buf = vec![0u16; 4096];
    let n = unsafe { GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

#[test]
#[ignore = "needs an interactive desktop session"]
fn types_and_pastes_into_a_real_edit_control() {
    // A hung desktop (focus, menus, clipboard) must fail the test, not stall CI.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(60));
        eprintln!("insert_windows: timed out after 60 s");
        std::process::exit(1);
    });
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class = wide("SayzapInsertTest");
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinst, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(0, class.as_ptr(), wide("Sayzap insert test").as_ptr(), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 100, 100, 600, 300, std::ptr::null_mut(), std::ptr::null_mut(), hinst, std::ptr::null());
        assert!(!hwnd.is_null());
        let edit = CreateWindowExW(0, wide("EDIT").as_ptr(), std::ptr::null(), WS_CHILD | WS_VISIBLE | WS_BORDER | (ES_MULTILINE as u32) | (ES_AUTOVSCROLL as u32), 10, 10, 560, 220, hwnd, std::ptr::null_mut(), hinst, std::ptr::null());
        assert!(!edit.is_null());
        ShowWindow(hwnd, SW_SHOW);
        // Windows only lets the process that received the last input take the foreground; a
        // synthetic Alt press satisfies that (the usual workaround for test harnesses).
        keybd_event(VK_MENU as u8, 0, 0, 0);
        SetForegroundWindow(hwnd);
        keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
        SetFocus(edit);
        pump_for(Duration::from_millis(400));
        let fg = GetForegroundWindow();
        eprintln!("foreground is our window: {}", fg == hwnd);
        assert_eq!(fg, hwnd, "couldn't bring the test window to the foreground; typed input would go elsewhere");

        // Typing happens on another thread; this one pumps messages so the EDIT receives them.
        let t = std::thread::spawn(|| sayzap_platform::insert_text("Typed by Sayzap: café ✓", &InsertMethod::Type, true, None));
        pump_for(Duration::from_millis(1200));
        let typed = t.join().unwrap();
        eprintln!("type result: {typed:?}; text now {:?}", edit_text(edit));
        assert!(edit_text(edit).contains("Typed by Sayzap: café ✓"), "typing didn't reach the control");

        sayzap_platform::copy_to_clipboard("previous clipboard").unwrap();
        let t = std::thread::spawn(|| sayzap_platform::insert_text(" | Pasted line one\nline two", &InsertMethod::Paste, true, None));
        pump_for(Duration::from_millis(1500));
        let pasted = t.join().unwrap();
        let text = edit_text(edit);
        eprintln!("paste result: {pasted:?}; text now {text:?}");
        assert!(text.contains("Pasted line one"), "paste didn't reach the control");
        // The user's clipboard comes back afterwards.
        pump_for(Duration::from_millis(900));
        DestroyWindow(hwnd);
    }
}
