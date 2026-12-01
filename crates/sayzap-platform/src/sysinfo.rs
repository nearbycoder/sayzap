//! Machine facts for model sizing.

pub fn cpu_threads() -> u32 {
    std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(4)
}

/// Total physical memory in MB (0 when unknown).
pub fn total_ram_mb() -> u64 {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("/usr/sbin/sysctl").args(["-n", "hw.memsize"]).output();
        if let Ok(out) = out {
            if let Ok(bytes) = String::from_utf8_lossy(&out.stdout).trim().parse::<u64>() {
                return bytes / (1024 * 1024);
            }
        }
        0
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

/// "macOS 27.3", "Windows 11", "Ubuntu 24.04" — for the About screen and support.
pub fn os_description() -> String {
    #[cfg(target_os = "macos")]
    {
        let v = std::process::Command::new("/usr/bin/sw_vers").arg("-productVersion").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        format!("macOS {v}")
    }
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|s| s.lines().find(|l| l.starts_with("PRETTY_NAME=")).map(|l| l.trim_start_matches("PRETTY_NAME=").trim_matches('"').to_string()))
            .unwrap_or_else(|| "Linux".into())
    }
    #[cfg(windows)]
    {
        "Windows".into()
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
