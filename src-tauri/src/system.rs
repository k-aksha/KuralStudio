//! Small facts about this computer for the setup preflight and diagnostics.

use std::path::Path;

pub fn os_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(windows) {
        "Windows"
    } else {
        "Linux"
    }
}

/// Hardware architecture the app runs on. On a Mac this is the real chip
/// even when the app itself is translated by Rosetta.
pub fn arch() -> String {
    #[cfg(target_os = "macos")]
    {
        if sysctl_u64("sysctl.proc_translated") == Some(1) {
            return "aarch64".into();
        }
    }
    std::env::consts::ARCH.to_string()
}

/// "14.6.1" on macOS; "" where not known.
pub fn os_version() -> String {
    #[cfg(target_os = "macos")]
    {
        return sysctl_string("kern.osproductversion").unwrap_or_default();
    }
    #[allow(unreachable_code)]
    String::new()
}

/// Physical memory in bytes (0 if unknown).
pub fn ram_bytes() -> u64 {
    #[cfg(target_os = "macos")]
    {
        return sysctl_u64("hw.memsize").unwrap_or(0);
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut status) } != 0 {
            return status.ullTotalPhys;
        }
        return 0;
    }
    #[allow(unreachable_code)]
    0
}

/// Bytes free for this user on the volume holding `path` (0 if unknown).
/// Walks up to the nearest existing folder first.
pub fn free_disk_bytes(path: &Path) -> u64 {
    let mut probe = path.to_path_buf();
    while !probe.exists() {
        if !probe.pop() {
            return 0;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let Ok(c_path) = std::ffi::CString::new(probe.as_os_str().as_bytes()) else {
            return 0;
        };
        let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c_path.as_ptr(), &mut stats) } == 0 {
            return (stats.f_bavail as u64).saturating_mul(stats.f_frsize as u64);
        }
        return 0;
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let wide: Vec<u16> = probe.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut available = 0u64;
        if unsafe {
            GetDiskFreeSpaceExW(wide.as_ptr(), &mut available, std::ptr::null_mut(), std::ptr::null_mut())
        } != 0
        {
            return available;
        }
        return 0;
    }
    #[allow(unreachable_code)]
    0
}

/// Can we create files in `dir`? (Catches read-only or locked-down folders.)
pub fn writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".write-test-{}", uuid::Uuid::new_v4()));
    let ok = std::fs::write(&probe, b"ok").is_ok();
    let _ = std::fs::remove_file(probe);
    ok
}

#[cfg(target_os = "macos")]
fn sysctl_u64(name: &str) -> Option<u64> {
    let name = std::ffi::CString::new(name).ok()?;
    let mut value = 0u64;
    let mut size = std::mem::size_of::<u64>();
    let rc = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            (&mut value as *mut u64).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    // Some keys are 32-bit; the low bytes land first on little-endian Macs.
    (rc == 0).then_some(if size == 4 { value & 0xffff_ffff } else { value })
}

#[cfg(target_os = "macos")]
fn sysctl_string(name: &str) -> Option<String> {
    let name = std::ffi::CString::new(name).ok()?;
    let mut buffer = [0u8; 64];
    let mut size = buffer.len();
    let rc = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            buffer.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 {
        return None;
    }
    let text = &buffer[..size.min(buffer.len())];
    let end = text.iter().position(|byte| *byte == 0).unwrap_or(text.len());
    Some(String::from_utf8_lossy(&text[..end]).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_this_machine() {
        assert!(ram_bytes() > 1_000_000_000 || cfg!(not(any(target_os = "macos", windows))));
        assert!(free_disk_bytes(&std::env::temp_dir().join("does/not/exist/yet")) > 0);
        if cfg!(target_os = "macos") {
            assert!(os_version().split('.').next().unwrap().parse::<u32>().unwrap() >= 11);
        }
        assert!(writable(&std::env::temp_dir().join(format!("ks-w-{}", uuid::Uuid::new_v4()))));
    }
}
