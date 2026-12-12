//! Machine facts for model sizing.

pub fn cpu_threads() -> u32 {
    std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(4)
}

#[cfg(target_os = "macos")]
mod macos_sysctl {
    use std::ffi::{CStr, c_char, c_int, c_void};

    unsafe extern "C" {
        fn sysctlbyname(name: *const c_char, oldp: *mut c_void, oldlenp: *mut usize, newp: *mut c_void, newlen: usize) -> c_int;
    }

    pub fn u64_val(name: &CStr) -> Option<u64> {
        let mut val = 0u64;
        let mut len = std::mem::size_of::<u64>();
        // SAFETY: `name` is a NUL-terminated C string; `val` is writable for `len` bytes.
        let rc = unsafe { sysctlbyname(name.as_ptr(), (&mut val as *mut u64).cast(), &mut len, std::ptr::null_mut(), 0) };
        (rc == 0 && len == std::mem::size_of::<u64>()).then_some(val)
    }

    pub fn string_val(name: &CStr) -> Option<String> {
        let mut buf = [0u8; 128];
        let mut len = buf.len();
        // SAFETY: `name` is a NUL-terminated C string; `buf` is writable for `len` bytes.
        let rc = unsafe { sysctlbyname(name.as_ptr(), buf.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) };
        if rc != 0 || len == 0 {
            return None;
        }
        let slice = &buf[..len.min(buf.len())];
        let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
        let s = std::str::from_utf8(&slice[..end]).ok()?.trim();
        (!s.is_empty()).then(|| s.to_string())
    }
}

/// Total physical memory in MB (0 when unknown).
pub fn total_ram_mb() -> u64 {
    #[cfg(target_os = "macos")]
    {
        macos_sysctl::u64_val(c"hw.memsize").map(|bytes| bytes / (1024 * 1024)).unwrap_or(0)
    }
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|s| s.lines().find(|l| l.starts_with("MemTotal:")).and_then(|l| l.split_whitespace().nth(1)).and_then(|kb| kb.parse::<u64>().ok()))
            .map(|kb| kb / 1024)
            .unwrap_or(0)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        // SAFETY: plain Win32 call with a correctly sized, zeroed struct.
        unsafe {
            let mut st: MEMORYSTATUSEX = std::mem::zeroed();
            st.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut st) != 0 {
                return st.ullTotalPhys / (1024 * 1024);
            }
        }
        0
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    0
}

#[cfg(windows)]
fn windows_os_description() -> String {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let read_sz = |val_name: &str| -> Option<String> {
        let subkey = crate::windows::wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
        let name = crate::windows::wide(val_name);
        let mut buf = [0u16; 128];
        let mut bytes = (buf.len() * 2) as u32;
        // SAFETY: read-only registry query into a stack UTF-16 buffer.
        let rc = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut bytes) };
        if rc != 0 || bytes < 2 {
            return None;
        }
        let units = (bytes as usize / 2).min(buf.len());
        let end = buf[..units].iter().position(|&u| u == 0).unwrap_or(units);
        let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        (!s.is_empty()).then_some(s)
    };
    let build: u32 = read_sz("CurrentBuildNumber").and_then(|s| s.parse().ok()).unwrap_or(0);
    let major = if build >= 22_000 { "Windows 11" } else if build > 0 { "Windows 10" } else { "Windows" };
    match read_sz("DisplayVersion") {
        Some(ver) => format!("{major} {ver}"),
        None => major.to_string(),
    }
}

/// "macOS 27.3", "Windows 11 24H2", "Ubuntu 24.04" — for the About screen and support.
pub fn os_description() -> String {
    #[cfg(target_os = "macos")]
    {
        match macos_sysctl::string_val(c"kern.osproductversion") {
            Some(v) => format!("macOS {v}"),
            None => "macOS".into(),
        }
    }
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("PRETTY_NAME="))
                    .map(|l| l.trim_start_matches("PRETTY_NAME=").trim_matches(['"', '\'']).to_string())
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Linux".into())
    }
    #[cfg(windows)]
    {
        windows_os_description()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    "unknown".into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn reports_something_plausible() {
        assert!(super::cpu_threads() >= 1);
        let ram = super::total_ram_mb();
        assert!(ram == 0 || ram > 512, "{ram}");
        assert!(!super::os_description().is_empty());
    }
}
