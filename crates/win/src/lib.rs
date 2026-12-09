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

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;

    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DWM_WINDOW_CORNER_PREFERENCE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmSetWindowAttribute,
    };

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
