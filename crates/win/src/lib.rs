//! Small, safe wrappers around the Windows APIs Handyman uses. Every function here is safe
//! to call; the `unsafe` stays inside this crate. On other systems each one does nothing,
//! so the rest of the code builds and tests anywhere.

/// Gives a window square corners. Windows 11 rounds every window by default, and
/// Handyman's main window is square by design. Takes the raw `HWND` value. Does nothing
/// on Windows 10, which has no rounded corners, or on other systems.
pub fn square_corners(hwnd: isize) {
    #[cfg(windows)]
    imp::square_corners(hwnd);
    #[cfg(not(windows))]
    let _ = hwnd;
}

use std::time::Duration;

/// Whether the PC runs on mains power. Desktops, which have no battery, always do.
/// `None` when Windows can't tell, and on other systems.
pub fn plugged_in() -> Option<bool> {
    #[cfg(windows)]
    return imp::plugged_in();
    #[cfg(not(windows))]
    None
}

/// How long since the last key press or mouse move. `None` on other systems.
pub fn idle_time() -> Option<Duration> {
    #[cfg(windows)]
    return imp::idle_time();
    #[cfg(not(windows))]
    None
}

/// Free space on a drive, such as "C:" or "D:\\", that this user can use. `None` if the
/// drive isn't there, and on other systems.
pub fn free_bytes(drive: &str) -> Option<u64> {
    #[cfg(windows)]
    return imp::free_bytes(&drive_root(drive));
    #[cfg(not(windows))]
    {
        let _ = drive_root(drive);
        None
    }
}

/// "C", "C:" and "c:\\" all mean the root of drive C.
fn drive_root(drive: &str) -> String {
    let letter = drive.trim().trim_end_matches(['\\', '/']).trim_end_matches(':');
    format!("{}:\\", letter.to_uppercase())
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::time::Duration;

    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DWM_WINDOW_CORNER_PREFERENCE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmSetWindowAttribute,
    };
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows::core::HSTRING;

    /// `BatteryFlag` when the PC has no battery.
    const NO_BATTERY: u8 = 128;

    pub fn plugged_in() -> Option<bool> {
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: `status` is a valid, writable SYSTEM_POWER_STATUS for the whole call.
        unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
        match (status.ACLineStatus, status.BatteryFlag) {
            (_, NO_BATTERY) | (1, _) => Some(true),
            (0, _) => Some(false),
            _ => None,
        }
    }

    pub fn idle_time() -> Option<Duration> {
        let mut info = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: `info` is a valid LASTINPUTINFO with `cbSize` set, as the call requires.
        if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
            return None;
        }
        // SAFETY: no arguments; it only reads the tick count.
        let now = unsafe { GetTickCount() };
        // Both are 32-bit millisecond counters that wrap every 49.7 days.
        Some(Duration::from_millis(u64::from(now.wrapping_sub(info.dwTime))))
    }

    pub fn free_bytes(root: &str) -> Option<u64> {
        let mut free = 0u64;
        // SAFETY: the path is a valid, NUL-terminated wide string for the whole call, and
        // `free` is a valid u64 to write to. The other outputs are not asked for.
        unsafe { GetDiskFreeSpaceExW(&HSTRING::from(root), Some(&mut free), None, None) }.ok()?;
        Some(free)
    }

    pub fn square_corners(hwnd: isize) {
        let preference: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_DONOTROUND;
        // SAFETY: the pointer and size describe `preference`, which lives for the whole call.
        // An invalid or stale handle makes the call fail; it cannot corrupt memory. Windows 10
        // does not know this attribute and returns an error, which is fine to ignore.
        let _ = unsafe {
            DwmSetWindowAttribute(
                HWND(hwnd as *mut c_void),
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const preference).cast::<c_void>(),
                size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
            )
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drive_names() {
        for name in ["C", "C:", "c:\\", " c:/ "] {
            assert_eq!(drive_root(name), "C:\\");
        }
    }
}
