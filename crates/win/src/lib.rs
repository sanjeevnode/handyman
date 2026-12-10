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

use std::path::{Path, PathBuf};
use std::time::Duration;

mod apps;
mod links;
mod powershell;
mod web;
pub use apps::{
    Memory, NetworkAdapter, OpenApp, PowerOff, Program, ask_program_to_close, ask_to_close, can_hibernate,
    carries_traffic, disconnect_vpn, force_close, is_running, lock, memory, network_adapters, open_apps, power_off,
    program_name, programs, run_for_output, run_quietly, still_open, suspend, vpn_connections,
};
pub use links::{Link, make_link, name_app_id, set_app_id};
pub use powershell::{AsAdmin, powershell_encoded, run_as_admin};
pub use web::{fetch_text, open_link, windows_version};

/// Folders Windows keeps track of. Each can live somewhere other than its usual place:
/// moved to another drive, or into OneDrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnownFolder {
    /// The user folder, such as `C:\Users\Sam`.
    Profile,
    Desktop,
    Documents,
    Downloads,
    Pictures,
    /// Where Win + PrtScn and the Snipping Tool save, usually `Pictures\Screenshots`.
    Screenshots,
    /// The user's own Programs folder in the Start menu.
    StartMenu,
}

/// Where a known folder is on this PC. Asks Windows, so a folder that was moved is found
/// where it is now. On other systems it guesses from the home folder, for development.
pub fn known_folder(folder: KnownFolder) -> Option<PathBuf> {
    #[cfg(windows)]
    return imp::known_folder(folder);
    #[cfg(not(windows))]
    {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        Some(match folder {
            KnownFolder::Profile => home,
            KnownFolder::Desktop => home.join("Desktop"),
            KnownFolder::Documents => home.join("Documents"),
            KnownFolder::Downloads => home.join("Downloads"),
            KnownFolder::Pictures => home.join("Pictures"),
            KnownFolder::Screenshots => home.join("Pictures").join("Screenshots"),
            KnownFolder::StartMenu => home.join("Start Menu").join("Programs"),
        })
    }
}

/// The names of the apps that have a file open, such as "Microsoft Word", asked of
/// Windows' Restart Manager. Empty when none do, when Windows can't tell, and on other
/// systems. Takes a moment, so call it only for a file that turned out to be in use.
pub fn who_is_using(path: &Path) -> Vec<String> {
    #[cfg(windows)]
    return imp::who_is_using(path);
    #[cfg(not(windows))]
    {
        let _ = path;
        Vec::new()
    }
}

/// Moves a file to `to`, which must not exist yet: if something is already there, this
/// fails with `AlreadyExists` rather than replacing it. Across drives the file is copied,
/// then the original deleted. The folder `to` goes into must exist.
pub fn move_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    return imp::move_no_replace(from, to);
    #[cfg(not(windows))]
    {
        // A hard link can't replace anything. It needs the same drive; across drives the
        // copy goes to a file that must be new.
        match std::fs::hard_link(from, to) {
            Ok(()) => std::fs::remove_file(from),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Err(error),
            Err(_) => {
                let mut source = std::fs::File::open(from)?;
                let mut target = std::fs::OpenOptions::new().write(true).create_new(true).open(to)?;
                if let Err(error) = std::io::copy(&mut source, &mut target) {
                    drop(target);
                    let _ = std::fs::remove_file(to);
                    return Err(error);
                }
                std::fs::remove_file(from)
            }
        }
    }
}

/// While this is alive, the current thread runs in Windows' background mode: low CPU,
/// disk and memory priority, so the PC stays quick while a task scans or deletes.
/// Dropping it ends background mode. Does nothing on other systems.
pub struct BackgroundMode {
    #[cfg(windows)]
    started: bool,
    // Background mode belongs to one thread, so this must not move to another.
    _not_send: std::marker::PhantomData<*const ()>,
}

/// Starts background mode for the current thread. See [`BackgroundMode`].
pub fn background_mode() -> BackgroundMode {
    BackgroundMode {
        #[cfg(windows)]
        started: imp::set_background_mode(true),
        _not_send: std::marker::PhantomData,
    }
}

impl Drop for BackgroundMode {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.started {
            imp::set_background_mode(false);
        }
    }
}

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

/// A drive's size and its free space for this user, in bytes. `None` if the drive isn't
/// there, and on other systems.
pub fn disk_space(drive: &str) -> Option<DiskSpace> {
    #[cfg(windows)]
    return imp::disk_space(&drive_root(drive));
    #[cfg(not(windows))]
    {
        let _ = drive_root(drive);
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskSpace {
    pub total: u64,
    pub free: u64,
}

/// "C", "C:" and "c:\\" all mean the root of drive C.
fn drive_root(drive: &str) -> String {
    let letter = drive.trim().trim_end_matches(['\\', '/']).trim_end_matches(':');
    format!("{}:\\", letter.to_uppercase())
}

#[cfg(windows)]
mod imp {
    use std::ffi::{OsString, c_void};
    use std::os::windows::ffi::OsStringExt;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS, HWND};
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::System::RestartManager::{
        CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources, RmStartSession,
    };
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN, THREAD_MODE_BACKGROUND_END,
    };
    use windows::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Pictures, FOLDERID_Profile,
        FOLDERID_Programs, FOLDERID_Screenshots, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
    };
    use windows::core::{PCWSTR, PWSTR};

    use super::KnownFolder;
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

    pub fn move_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
        use windows::Win32::Storage::FileSystem::{MOVEFILE_COPY_ALLOWED, MOVEFILE_WRITE_THROUGH, MoveFileExW};
        // Without MOVEFILE_REPLACE_EXISTING, Windows refuses to replace a file that's there.
        // SAFETY: both paths are valid, NUL-terminated wide strings for the whole call.
        unsafe {
            MoveFileExW(
                &HSTRING::from(from),
                &HSTRING::from(to),
                MOVEFILE_COPY_ALLOWED | MOVEFILE_WRITE_THROUGH,
            )
        }
        .map_err(|error| std::io::Error::from_raw_os_error(error.code().0 & 0xFFFF))
    }

    pub fn free_bytes(root: &str) -> Option<u64> {
        let mut free = 0u64;
        // SAFETY: the path is a valid, NUL-terminated wide string for the whole call, and
        // `free` is a valid u64 to write to. The other outputs are not asked for.
        unsafe { GetDiskFreeSpaceExW(&HSTRING::from(root), Some(&mut free), None, None) }.ok()?;
        Some(free)
    }

    pub fn disk_space(root: &str) -> Option<super::DiskSpace> {
        let (mut free, mut total) = (0u64, 0u64);
        // SAFETY: the path is a valid, NUL-terminated wide string for the whole call, and
        // `free` and `total` are valid u64s to write to. The third output isn't asked for.
        unsafe { GetDiskFreeSpaceExW(&HSTRING::from(root), Some(&mut free), Some(&mut total), None) }.ok()?;
        Some(super::DiskSpace { total, free })
    }

    pub fn known_folder(folder: KnownFolder) -> Option<PathBuf> {
        let id = match folder {
            KnownFolder::Profile => FOLDERID_Profile,
            KnownFolder::Desktop => FOLDERID_Desktop,
            KnownFolder::Documents => FOLDERID_Documents,
            KnownFolder::Downloads => FOLDERID_Downloads,
            KnownFolder::Pictures => FOLDERID_Pictures,
            KnownFolder::Screenshots => FOLDERID_Screenshots,
            KnownFolder::StartMenu => FOLDERID_Programs,
        };
        // SAFETY: `id` is a valid GUID that lives for the whole call. On success Windows
        // returns a NUL-terminated string it allocated, which is copied and then freed
        // once with CoTaskMemFree, as the documentation requires.
        unsafe {
            let raw = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None).ok()?;
            let path = PathBuf::from(OsString::from_wide(raw.as_wide()));
            CoTaskMemFree(Some(raw.0 as *const c_void));
            Some(path)
        }
    }

    pub fn who_is_using(path: &Path) -> Vec<String> {
        let mut session = 0u32;
        let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
        // SAFETY: `session` is writable, and `key` has room for the session key and its
        // NUL, as the call requires.
        if unsafe { RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())) } != ERROR_SUCCESS {
            return Vec::new();
        }
        let names = apps_using(session, path);
        // SAFETY: `session` came from RmStartSession above and is ended once.
        let _ = unsafe { RmEndSession(session) };
        names
    }

    fn apps_using(session: u32, path: &Path) -> Vec<String> {
        let wide = windows::core::HSTRING::from(path);
        let files = [PCWSTR(wide.as_ptr())];
        // SAFETY: `files` holds one valid NUL-terminated string that outlives the call.
        if unsafe { RmRegisterResources(session, Some(&files), None, None) } != ERROR_SUCCESS {
            return Vec::new();
        }
        let mut apps: Vec<RM_PROCESS_INFO> = Vec::new();
        // The list can grow between asking for its size and reading it, so try a few times.
        for _ in 0..3 {
            let mut needed = 0u32;
            let mut count = apps.len() as u32;
            let mut reasons = 0u32;
            let buffer = (!apps.is_empty()).then_some(apps.as_mut_ptr());
            // SAFETY: `buffer` is either absent with `count` 0, which asks for the size, or
            // points to `apps`, which has room for exactly `count` entries. The other
            // pointers are to writable locals.
            let result = unsafe { RmGetList(session, &mut needed, &mut count, buffer, &mut reasons) };
            if result == ERROR_SUCCESS {
                apps.truncate(count as usize);
                let mut names: Vec<String> = apps
                    .iter()
                    .map(|app| {
                        let end = app
                            .strAppName
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(app.strAppName.len());
                        String::from_utf16_lossy(&app.strAppName[..end])
                    })
                    .filter(|name| !name.is_empty())
                    .collect();
                names.dedup();
                return names;
            }
            if result != ERROR_MORE_DATA {
                return Vec::new();
            }
            apps = vec![RM_PROCESS_INFO::default(); needed as usize];
        }
        Vec::new()
    }

    /// Turns background mode on or off for this thread. Returns whether it worked.
    pub fn set_background_mode(on: bool) -> bool {
        let mode = if on {
            THREAD_MODE_BACKGROUND_BEGIN
        } else {
            THREAD_MODE_BACKGROUND_END
        };
        // SAFETY: GetCurrentThread returns a pseudo handle that is always valid for the
        // calling thread and needs no closing.
        unsafe { SetThreadPriority(GetCurrentThread(), mode) }.is_ok()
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
    fn a_move_never_replaces_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a.txt"), dir.path().join("b.txt"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        let error = move_no_replace(&a, &b).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "b");

        let c = dir.path().join("c.txt");
        move_no_replace(&a, &c).unwrap();
        assert!(!a.exists());
        assert_eq!(std::fs::read_to_string(&c).unwrap(), "a");
    }

    #[test]
    fn known_folders_are_found() {
        let profile = known_folder(KnownFolder::Profile).expect("a user folder");
        let downloads = known_folder(KnownFolder::Downloads).expect("a Downloads folder");
        assert!(profile.is_absolute());
        assert!(downloads.is_absolute());
    }

    #[test]
    fn nobody_is_using_a_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(who_is_using(&file), Vec::<String>::new());
    }

    #[test]
    fn background_mode_starts_and_ends() {
        let mode = background_mode();
        drop(mode);
        let _again = background_mode();
    }

    #[test]
    fn drive_names() {
        for name in ["C", "C:", "c:\\", " c:/ "] {
            assert_eq!(drive_root(name), "C:\\");
        }
    }

    #[test]
    fn only_real_addresses_mean_an_adapter_carries_traffic() {
        let carries = |text: &str| carries_traffic(text.parse().unwrap());
        for real in [
            "10.8.0.6",
            "100.101.102.103",
            "192.168.1.20",
            "fd7a:115c:a1e0::1",
            "2001:db8::5",
        ] {
            assert!(carries(real), "{real}");
        }
        for none in [
            "169.254.10.20",
            "127.0.0.1",
            "0.0.0.0",
            "fe80::1",
            "febf::1",
            "::1",
            "::",
        ] {
            assert!(!carries(none), "{none}");
        }
    }

    #[test]
    fn a_program_s_output_is_read_and_a_slow_one_is_ended() {
        #[cfg(windows)]
        let (shell, say, wait) = (
            "cmd",
            ["/C", "echo said& echo oops 1>&2"],
            ["/C", "ping -n 6 127.0.0.1 >NUL"],
        );
        #[cfg(not(windows))]
        let (shell, say, wait) = ("sh", ["-c", "echo said; echo oops >&2"], ["-c", "sleep 5"]);
        let said = run_for_output(Path::new(shell), &say, Duration::from_secs(20))
            .unwrap()
            .unwrap();
        assert!(said.contains("said") && said.contains("oops"), "{said}");
        let started = std::time::Instant::now();
        assert_eq!(
            run_for_output(Path::new(shell), &wait, Duration::from_millis(300)).unwrap(),
            None
        );
        assert!(started.elapsed() < Duration::from_secs(4));
    }
}
