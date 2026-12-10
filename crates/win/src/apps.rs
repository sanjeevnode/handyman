//! Open apps, running programs, memory and power: the parts of Windows that Close
//! everything, Free up memory and the power buttons need.
//!
//! Apps are closed the polite way, as clicking their X does: Windows sends them a close
//! message, and they can save work or ask the user first. [`force_close`] is only for
//! when the user picks Force close, or for programs on their own "Also close" list.

use std::path::PathBuf;
use std::time::Duration;

/// An app with at least one window on the taskbar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenApp {
    /// The name people know, such as "Google Chrome", from the program's description.
    pub name: String,
    /// The program file's name, lowercase, such as "chrome.exe".
    pub exe: String,
    pub path: Option<PathBuf>,
    /// Its taskbar windows, as raw `HWND` values.
    pub windows: Vec<isize>,
    /// The processes those windows belong to.
    pub pids: Vec<u32>,
    /// Whether any of its windows is on another of Windows' virtual desktops, where a
    /// question it asks before closing, such as whether to save, shows up.
    pub elsewhere: bool,
}

/// A running program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub pid: u32,
    /// The program file's name, lowercase, such as "slack.exe".
    pub exe: String,
    pub path: Option<PathBuf>,
    /// Memory it uses that no other program shares, in bytes. Zero when Windows won't say.
    pub memory: u64,
}

/// The PC's memory, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub total: u64,
    pub used: u64,
}

/// What ends the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerOff {
    ShutDown,
    Restart,
    SignOut,
}

/// The apps with windows on the taskbar of any of Windows' virtual desktops, one entry per
/// program, leaving out Handyman. Empty on other systems.
pub fn open_apps() -> Vec<OpenApp> {
    #[cfg(windows)]
    return imp::open_apps();
    #[cfg(not(windows))]
    Vec::new()
}

/// Asks windows to close, as clicking their X does. Returns at once; see [`still_open`].
pub fn ask_to_close(windows: &[isize]) {
    #[cfg(windows)]
    imp::ask_to_close(windows);
    #[cfg(not(windows))]
    let _ = windows;
}

/// Which of these windows are still open.
pub fn still_open(windows: &[isize]) -> Vec<isize> {
    #[cfg(windows)]
    return imp::still_open(windows);
    #[cfg(not(windows))]
    {
        let _ = windows;
        Vec::new()
    }
}

/// Every running program this user can see. Empty on other systems.
pub fn programs() -> Vec<Program> {
    #[cfg(windows)]
    return imp::programs();
    #[cfg(not(windows))]
    Vec::new()
}

/// Asks a program to close by sending a close message to every window it has, hidden
/// ones included, which is how tray apps hear it.
pub fn ask_program_to_close(pid: u32) {
    #[cfg(windows)]
    imp::ask_program_to_close(pid);
    #[cfg(not(windows))]
    let _ = pid;
}

/// Whether a program is still running.
pub fn is_running(pid: u32) -> bool {
    #[cfg(windows)]
    return imp::is_running(pid);
    #[cfg(not(windows))]
    {
        let _ = pid;
        false
    }
}

/// Ends a program at once. Unsaved work in it is lost, so only after the user says so.
pub fn force_close(pid: u32) -> std::io::Result<()> {
    #[cfg(windows)]
    return imp::force_close(pid);
    #[cfg(not(windows))]
    {
        let _ = pid;
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

/// How much memory the PC has and uses. `None` on other systems.
pub fn memory() -> Option<Memory> {
    #[cfg(windows)]
    return imp::memory();
    #[cfg(not(windows))]
    None
}

/// The name people know a program by, such as "Google Chrome", from its description.
pub fn program_name(path: &std::path::Path) -> Option<String> {
    #[cfg(windows)]
    return imp::program_name(path);
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

/// Shuts down, restarts or signs out. Apps get the usual chance to save, and Windows
/// shows its own screen if one is holding things up: nothing is forced.
pub fn power_off(how: PowerOff) -> std::io::Result<()> {
    #[cfg(windows)]
    return imp::power_off(how);
    #[cfg(not(windows))]
    {
        let _ = how;
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

/// Puts the PC to sleep, or into hibernation.
pub fn suspend(hibernate: bool) -> std::io::Result<()> {
    #[cfg(windows)]
    return imp::suspend(hibernate);
    #[cfg(not(windows))]
    {
        let _ = hibernate;
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

/// Whether hibernation is turned on in Windows.
pub fn can_hibernate() -> bool {
    #[cfg(windows)]
    return imp::can_hibernate();
    #[cfg(not(windows))]
    false
}

/// Locks the PC, as Win + L does.
pub fn lock() -> std::io::Result<()> {
    #[cfg(windows)]
    return imp::lock();
    #[cfg(not(windows))]
    Err(std::io::ErrorKind::Unsupported.into())
}

/// The names of Windows' own VPN connections that are connected now. Empty on other
/// systems.
pub fn vpn_connections() -> Vec<String> {
    #[cfg(windows)]
    return imp::vpn_connections();
    #[cfg(not(windows))]
    Vec::new()
}

/// Disconnects one of Windows' own VPN connections, by name. Returns whether it was
/// connected.
pub fn disconnect_vpn(name: &str) -> bool {
    #[cfg(windows)]
    return imp::disconnect_vpn(name);
    #[cfg(not(windows))]
    {
        let _ = name;
        false
    }
}

/// A network adapter, as Windows lists it. Close everything looks through these for VPN
/// tunnels, so it sees a VPN even when Handyman has no command for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkAdapter {
    /// Its name under Network Connections, such as "Ethernet 3".
    pub name: String,
    /// The driver's description, such as "Cisco Secure Client Virtual Miniport Adapter".
    pub description: String,
    /// The interface type Windows gives it: 6 is Ethernet, 23 a dial-up or VPN link (PPP),
    /// 53 a virtual adapter and 131 a tunnel.
    pub kind: u32,
    /// It is up and has an address that carries traffic, see [`carries_traffic`].
    pub connected: bool,
}

/// The PC's network adapters. Empty on other systems.
pub fn network_adapters() -> Vec<NetworkAdapter> {
    #[cfg(windows)]
    return imp::network_adapters();
    #[cfg(not(windows))]
    Vec::new()
}

/// Whether an adapter with this address carries traffic. Windows gives an adapter with no
/// network a link-local address (169.254.x.x or fe80::), and some VPN apps keep their
/// adapter up with no address at all while they are off.
pub fn carries_traffic(address: std::net::IpAddr) -> bool {
    match address {
        std::net::IpAddr::V4(v4) => !(v4.is_link_local() || v4.is_loopback() || v4.is_unspecified()),
        std::net::IpAddr::V6(v6) => {
            let link_local = v6.segments()[0] & 0xffc0 == 0xfe80;
            !(link_local || v6.is_loopback() || v6.is_unspecified())
        }
    }
}

/// Runs a program without a console window and waits for it, up to `limit`. Returns
/// whether it ended well; a program still going at the limit is left running.
pub fn run_quietly(program: &std::path::Path, args: &[&str], limit: Duration) -> std::io::Result<bool> {
    let mut command = quiet_command(program, args);
    command
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut child = command.spawn()?;
    Ok(wait_for(&mut child, limit)?.is_some_and(|status| status.success()))
}

/// Runs a program with no window and returns what it printed, its output and then its
/// errors. `None` when it was still running after `limit`: it is then ended.
pub fn run_for_output(program: &std::path::Path, args: &[&str], limit: Duration) -> std::io::Result<Option<String>> {
    let mut command = quiet_command(program, args);
    command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = command.spawn()?;
    let output = drain(child.stdout.take());
    let errors = drain(child.stderr.take());
    if wait_for(&mut child, limit)?.is_none() {
        let _ = child.kill();
        let _ = child.wait();
        return Ok(None);
    }
    // A program it started may still hold the pipes open, so don't wait long for the rest.
    let rest = |pipe: std::sync::mpsc::Receiver<Vec<u8>>| pipe.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
    let mut text = rest(output);
    text.extend(rest(errors));
    Ok(Some(String::from_utf8_lossy(&text).into_owned()))
}

fn quiet_command(program: &std::path::Path, args: &[&str]) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    command.args(args).stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// CREATE_NO_WINDOW: no console window flashes up.
        const NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(NO_WINDOW);
    }
    command
}

/// Reads a pipe to its end on its own thread, so a program that prints a lot never waits
/// for us while we wait for it.
fn drain<R: std::io::Read + Send + 'static>(pipe: Option<R>) -> std::sync::mpsc::Receiver<Vec<u8>> {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut text);
        }
        let _ = send.send(text);
    });
    receive
}

/// How the program ended, or `None` if it is still running after `limit`.
fn wait_for(child: &mut std::process::Child, limit: Duration) -> std::io::Result<Option<std::process::ExitStatus>> {
    let started = std::time::Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if started.elapsed() >= limit {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The virtual desktops in Windows' list of them (the registry's `VirtualDesktopIDs`): one
/// 16-byte GUID each, as Windows lays a GUID out in memory. Returned as `u128`s in the order
/// GUIDs are written, so `{aa509086-5ca9-…}` starts with `0xaa509086`. Empty ones are left out.
#[cfg_attr(not(windows), allow(dead_code))]
fn desktop_ids(list: &[u8]) -> Vec<u128> {
    list.chunks_exact(16)
        .map(|id| {
            let part = |from: usize, to: usize| {
                id[from..to]
                    .iter()
                    .rev()
                    .fold(0u128, |sum, &byte| sum << 8 | u128::from(byte))
            };
            let tail = id[8..].iter().fold(0u128, |sum, &byte| sum << 8 | u128::from(byte));
            part(0, 4) << 96 | part(4, 6) << 80 | part(6, 8) << 64 | tail
        })
        .filter(|&id| id != 0)
        .collect()
}

#[cfg(windows)]
mod imp {
    use std::collections::BTreeMap;
    use std::ffi::{OsString, c_void};
    use std::os::windows::ffi::OsStringExt;
    use std::path::{Path, PathBuf};

    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LUID, WAIT_TIMEOUT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DWM_CLOAKED_SHELL, DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::Security::{
        AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Power::{IsPwrHibernateAllowed, SetSuspendState};
    use windows::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
    use windows::Win32::System::Shutdown::{
        EWX_LOGOFF, EWX_POWEROFF, EWX_REBOOT, ExitWindowsEx, LockWorkStation, SHTDN_REASON_FLAG_PLANNED,
        SHTDN_REASON_MAJOR_OTHER, SHTDN_REASON_MINOR_OTHER,
    };
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
    };
    use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetWindow, GetWindowLongPtrW, GetWindowTextLengthW,
        GetWindowTextW, GetWindowThreadProcessId, IsWindow, IsWindowVisible, PostMessageW, WM_CLOSE, WS_EX_APPWINDOW,
        WS_EX_TOOLWINDOW,
    };
    use windows::core::{BOOL, GUID, HSTRING, PCWSTR, PWSTR, w};

    use super::{Memory, OpenApp, PowerOff, Program};

    /// The program Store apps run inside.
    const FRAME_HOST: &str = "applicationframehost.exe";

    fn title_of(hwnd: HWND) -> String {
        let mut text = [0u16; 256];
        // SAFETY: reads a window's title into `text`.
        let len = unsafe { GetWindowTextW(hwnd, &mut text) };
        String::from_utf16_lossy(&text[..len.max(0) as usize])
    }

    /// Parts of Windows itself that look like windows on the taskbar but aren't apps.
    const SHELL_CLASSES: &[&str] = &["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Progman", "WorkerW"];

    struct Owned(HANDLE);

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: the handle was opened by this module and is closed once, here.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    fn open(pid: u32, access: windows::Win32::System::Threading::PROCESS_ACCESS_RIGHTS) -> Option<Owned> {
        // SAFETY: OpenProcess has no pointer arguments; a failure is an error result.
        unsafe { OpenProcess(access, false, pid) }.ok().map(Owned)
    }

    fn exe_path(pid: u32) -> Option<PathBuf> {
        let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
        let mut buffer = vec![0u16; 32_768];
        let mut len = buffer.len() as u32;
        // SAFETY: `buffer` holds `len` wide characters and outlives the call.
        unsafe { QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut len) }
            .ok()?;
        Some(PathBuf::from(OsString::from_wide(&buffer[..len as usize])))
    }

    fn lower_name(path: &Path) -> String {
        path.file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    }

    /// Whether a window is one a taskbar shows: visible, not owned by another window, not a
    /// tool window, and not part of the shell. It may still be hidden: see [`cloaked`].
    fn on_taskbar(hwnd: HWND) -> bool {
        // SAFETY: every call below only reads properties of a window handle Windows gave us.
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() {
                return false;
            }
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
            if style & WS_EX_TOOLWINDOW.0 != 0 || (owned && style & WS_EX_APPWINDOW.0 == 0) {
                return false;
            }
            if GetWindowTextLengthW(hwnd) == 0 {
                return false;
            }
            let mut class = [0u16; 64];
            let len = GetClassNameW(hwnd, &mut class);
            let class = String::from_utf16_lossy(&class[..len.max(0) as usize]);
            !SHELL_CLASSES.contains(&class.as_str())
        }
    }

    /// How Windows hides ("cloaks") a window, or 0 if it doesn't. A window on another virtual
    /// desktop is hidden by the shell, but so are windows that aren't really open, such as a
    /// Store app kept ready in the background: [`on_other_desktops`] tells them apart.
    fn cloaked(hwnd: HWND) -> u32 {
        let mut cloaked = 0u32;
        // SAFETY: `cloaked` is the u32 Windows writes for this attribute, 4 bytes.
        let read = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut cloaked).cast::<c_void>(), 4) };
        if read.is_ok() { cloaked } else { 0 }
    }

    /// The virtual desktops Windows lists, empty if it lists none.
    fn desktops() -> Vec<GUID> {
        const KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops");
        const VALUE: PCWSTR = w!("VirtualDesktopIDs");
        let mut size = 0u32;
        // SAFETY: asks only for the value's size, which Windows writes to `size`.
        let sized = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                KEY,
                VALUE,
                RRF_RT_REG_BINARY,
                None,
                None,
                Some(&mut size),
            )
        };
        if sized.is_err() || size == 0 {
            return Vec::new();
        }
        let mut list = vec![0u8; size as usize];
        // SAFETY: `list` holds `size` bytes, and Windows writes no more than that.
        let read = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                KEY,
                VALUE,
                RRF_RT_REG_BINARY,
                None,
                Some(list.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if read.is_err() {
            return Vec::new();
        }
        list.truncate(size as usize);
        super::desktop_ids(&list).into_iter().map(GUID::from_u128).collect()
    }

    /// Which of these hidden windows are on another of Windows' virtual desktops: one that
    /// Windows still lists, other than the desktop on screen.
    fn on_other_desktops(windows: &[isize]) -> Vec<isize> {
        if windows.is_empty() {
            return Vec::new();
        }
        let desktops = desktops();
        if desktops.len() < 2 {
            return Vec::new();
        }
        // A thread of its own, so COM can be set up for it whatever the caller's thread uses.
        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    // SAFETY: called once on this new thread, and undone below only if it worked.
                    let started = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
                    let found = ask_desktops(windows, &desktops);
                    if started {
                        // SAFETY: matches the successful CoInitializeEx on this thread, after
                        // `ask_desktops` has let go of every COM object.
                        unsafe { CoUninitialize() };
                    }
                    found
                })
                .join()
                .unwrap_or_default()
        })
    }

    fn ask_desktops(windows: &[isize], desktops: &[GUID]) -> Vec<isize> {
        // SAFETY: COM is set up on this thread.
        let manager: IVirtualDesktopManager =
            match unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL) } {
                Ok(manager) => manager,
                Err(_) => return Vec::new(),
            };
        windows
            .iter()
            .copied()
            .filter(|&raw| {
                let hwnd = HWND(raw as *mut c_void);
                // SAFETY: both only read which desktop a window is on; a window that has
                // closed since is an error, and is left out.
                unsafe {
                    manager
                        .GetWindowDesktopId(hwnd)
                        .is_ok_and(|desktop| desktops.contains(&desktop))
                        && manager
                            .IsWindowOnCurrentVirtualDesktop(hwnd)
                            .is_ok_and(|here| !here.as_bool())
                }
            })
            .collect()
    }

    unsafe extern "system" fn collect(hwnd: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` is the &mut Vec<HWND> passed to EnumWindows below, alive for the call.
        let found = unsafe { &mut *(found.0 as *mut Vec<HWND>) };
        found.push(hwnd);
        BOOL(1)
    }

    fn all_windows() -> Vec<HWND> {
        let mut found: Vec<HWND> = Vec::new();
        // SAFETY: the callback only pushes into `found`, which outlives the call.
        let _ = unsafe { EnumWindows(Some(collect), LPARAM((&raw mut found) as isize)) };
        found
    }

    fn pid_of(hwnd: HWND) -> u32 {
        let mut pid = 0u32;
        // SAFETY: `pid` is a valid u32 for the call to write.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        pid
    }

    pub fn open_apps() -> Vec<OpenApp> {
        let me = std::process::id();
        let windows: Vec<(HWND, u32)> = all_windows()
            .into_iter()
            .filter(|hwnd| on_taskbar(*hwnd))
            .map(|hwnd| (hwnd, cloaked(hwnd)))
            .collect();
        let hidden: Vec<isize> = windows
            .iter()
            .filter(|(_, cloak)| *cloak == DWM_CLOAKED_SHELL)
            .map(|(hwnd, _)| hwnd.0 as isize)
            .collect();
        let elsewhere = on_other_desktops(&hidden);
        let mut apps: BTreeMap<String, OpenApp> = BTreeMap::new();
        for (hwnd, cloak) in windows {
            let on_other_desktop = cloak != 0 && elsewhere.contains(&(hwnd.0 as isize));
            if cloak != 0 && !on_other_desktop {
                continue;
            }
            let pid = pid_of(hwnd);
            if pid == me || pid == 0 {
                continue;
            }
            let path = exe_path(pid);
            let exe = path.as_deref().map(lower_name).unwrap_or_default();
            // Store apps all run inside one frame program, so each is known by its title.
            let title = (exe == FRAME_HOST).then(|| title_of(hwnd));
            let key = title
                .clone()
                .map_or_else(|| exe.clone(), |title| format!("{exe}|{title}"));
            let app = apps.entry(key).or_insert_with(|| OpenApp {
                name: title.unwrap_or_else(|| {
                    path.as_deref()
                        .and_then(program_name)
                        .unwrap_or_else(|| exe.trim_end_matches(".exe").to_string())
                }),
                exe: exe.clone(),
                path: path.clone(),
                windows: Vec::new(),
                pids: Vec::new(),
                elsewhere: false,
            });
            app.elsewhere |= on_other_desktop;
            app.windows.push(hwnd.0 as isize);
            if !app.pids.contains(&pid) {
                app.pids.push(pid);
            }
        }
        apps.into_values().collect()
    }

    pub fn ask_to_close(windows: &[isize]) {
        for &raw in windows {
            // SAFETY: posting a message to a window that has gone fails harmlessly.
            let _ = unsafe { PostMessageW(Some(HWND(raw as *mut c_void)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
    }

    pub fn still_open(windows: &[isize]) -> Vec<isize> {
        windows
            .iter()
            .copied()
            .filter(|&raw| {
                let hwnd = HWND(raw as *mut c_void);
                // SAFETY: both only read whether a handle names a live, visible window.
                unsafe { IsWindow(Some(hwnd)).as_bool() && IsWindowVisible(hwnd).as_bool() }
            })
            .collect()
    }

    fn private_memory(pid: u32) -> u64 {
        let Some(process) = open(pid, PROCESS_QUERY_LIMITED_INFORMATION) else {
            return 0;
        };
        let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        // SAFETY: `counters` is a valid PROCESS_MEMORY_COUNTERS_EX of `size` bytes.
        let ok =
            unsafe { K32GetProcessMemoryInfo(process.0, (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(), size) };
        if ok.as_bool() { counters.PrivateUsage as u64 } else { 0 }
    }

    pub fn programs() -> Vec<Program> {
        // SAFETY: a snapshot of the process list; closed by Owned.
        let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
            return Vec::new();
        };
        let snapshot = Owned(snapshot);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = Vec::new();
        // SAFETY: `entry` is a valid PROCESSENTRY32W with dwSize set, as both calls require.
        let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_ok();
        while more {
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let exe = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
            let pid = entry.th32ProcessID;
            if pid != 0 {
                found.push(Program {
                    pid,
                    exe,
                    path: exe_path(pid),
                    memory: private_memory(pid),
                });
            }
            // SAFETY: as above.
            more = unsafe { Process32NextW(snapshot.0, &mut entry) }.is_ok();
        }
        found
    }

    pub fn ask_program_to_close(pid: u32) {
        let windows: Vec<isize> = all_windows()
            .into_iter()
            .filter(|hwnd| pid_of(*hwnd) == pid)
            .map(|hwnd| hwnd.0 as isize)
            .collect();
        ask_to_close(&windows);
    }

    pub fn is_running(pid: u32) -> bool {
        let Some(process) = open(pid, PROCESS_SYNCHRONIZE) else {
            return false;
        };
        // SAFETY: waits zero milliseconds on a process handle we own.
        let waited = unsafe { WaitForSingleObject(process.0, 0) };
        waited == WAIT_TIMEOUT
    }

    pub fn force_close(pid: u32) -> std::io::Result<()> {
        let process = open(pid, PROCESS_TERMINATE).ok_or_else(std::io::Error::last_os_error)?;
        // SAFETY: ends the process the handle names; the handle is ours.
        unsafe { TerminateProcess(process.0, 1) }
            .map_err(|error| std::io::Error::from_raw_os_error(error.code().0 & 0xFFFF))
    }

    pub fn memory() -> Option<Memory> {
        let mut status = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: `status` is a valid MEMORYSTATUSEX with dwLength set.
        unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
        Some(Memory {
            total: status.ullTotalPhys,
            used: status.ullTotalPhys.saturating_sub(status.ullAvailPhys),
        })
    }

    pub fn program_name(path: &Path) -> Option<String> {
        let file = HSTRING::from(path);
        // SAFETY: `file` is a valid, NUL-terminated wide string for the call.
        let size = unsafe { GetFileVersionInfoSizeW(&file, None) };
        if size == 0 {
            return None;
        }
        let mut block = vec![0u8; size as usize];
        // SAFETY: `block` has `size` writable bytes.
        unsafe { GetFileVersionInfoW(&file, None, size, block.as_mut_ptr().cast()) }.ok()?;

        let mut pointer: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        // SAFETY: reads the translation table from `block`, which stays alive and unmoved.
        let has = unsafe {
            VerQueryValueW(
                block.as_ptr().cast(),
                w!("\\VarFileInfo\\Translation"),
                &mut pointer,
                &mut len,
            )
        };
        let (language, code_page) = if has.as_bool() && len >= 4 && !pointer.is_null() {
            // SAFETY: the translation entry is two u16 values inside `block`.
            let pair = unsafe { std::slice::from_raw_parts(pointer.cast::<u16>(), 2) };
            (pair[0], pair[1])
        } else {
            (0x0409, 0x04B0)
        };
        let key = HSTRING::from(format!(
            "\\StringFileInfo\\{language:04x}{code_page:04x}\\FileDescription"
        ));
        // SAFETY: as above; the value points into `block`.
        let has = unsafe { VerQueryValueW(block.as_ptr().cast(), &key, &mut pointer, &mut len) };
        if !has.as_bool() || len == 0 || pointer.is_null() {
            return None;
        }
        // SAFETY: the value is `len` wide characters inside `block`, ending with NUL.
        let text = unsafe { std::slice::from_raw_parts(pointer.cast::<u16>(), len as usize) };
        let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
        let name = String::from_utf16_lossy(&text[..end]).trim().to_string();
        (!name.is_empty()).then_some(name)
    }

    /// Shutting down needs the shutdown privilege switched on for this process.
    fn allow_shutdown() -> std::io::Result<()> {
        let mut token = HANDLE::default();
        // SAFETY: opens this process's own token; closed by Owned.
        unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) }
            .map_err(|_| std::io::Error::last_os_error())?;
        let token = Owned(token);
        let mut luid = LUID::default();
        // SAFETY: `luid` is valid to write; the name is a constant wide string.
        unsafe { LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut luid) }
            .map_err(|_| std::io::Error::last_os_error())?;
        let privileges = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };
        // SAFETY: `privileges` is a valid TOKEN_PRIVILEGES for the call.
        unsafe { AdjustTokenPrivileges(token.0, false, Some(&privileges), 0, None, None) }
            .map_err(|_| std::io::Error::last_os_error())
    }

    pub fn power_off(how: PowerOff) -> std::io::Result<()> {
        let flags = match how {
            PowerOff::ShutDown => EWX_POWEROFF,
            PowerOff::Restart => EWX_REBOOT,
            PowerOff::SignOut => EWX_LOGOFF,
        };
        if how != PowerOff::SignOut {
            allow_shutdown()?;
        }
        let reason = SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_MINOR_OTHER | SHTDN_REASON_FLAG_PLANNED;
        // SAFETY: no pointers; without EWX_FORCE, apps get their usual chance to save.
        unsafe { ExitWindowsEx(flags, reason) }.map_err(|_| std::io::Error::last_os_error())
    }

    pub fn suspend(hibernate: bool) -> std::io::Result<()> {
        // SAFETY: no pointers. Returns zero on failure.
        let ok = unsafe { SetSuspendState(u8::from(hibernate), 0, 0) };
        if ok == 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    pub fn can_hibernate() -> bool {
        // SAFETY: no arguments.
        unsafe { IsPwrHibernateAllowed() != 0 }
    }

    fn connections() -> Vec<(windows::Win32::NetworkManagement::Rras::HRASCONN, String)> {
        use windows::Win32::NetworkManagement::Rras::{RASCONNW, RasEnumConnectionsW};
        let mut list = vec![
            RASCONNW {
                dwSize: size_of::<RASCONNW>() as u32,
                ..Default::default()
            };
            16
        ];
        let mut bytes = (list.len() * size_of::<RASCONNW>()) as u32;
        let mut count = 0u32;
        // SAFETY: `list` holds `bytes` bytes of RASCONNW, each with dwSize set.
        let status = unsafe { RasEnumConnectionsW(Some(list.as_mut_ptr()), &mut bytes, &mut count) };
        if status != 0 {
            return Vec::new();
        }
        list.iter()
            .take(count as usize)
            .map(|connection| {
                let name = connection.szEntryName;
                let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
                (connection.hrasconn, String::from_utf16_lossy(&name[..len]))
            })
            .collect()
    }

    pub fn vpn_connections() -> Vec<String> {
        connections().into_iter().map(|(_, name)| name).collect()
    }

    pub fn disconnect_vpn(name: &str) -> bool {
        use windows::Win32::NetworkManagement::Rras::RasHangUpW;
        let Some((handle, _)) = connections().into_iter().find(|(_, found)| found == name) else {
            return false;
        };
        // SAFETY: the handle came from RasEnumConnectionsW just now.
        unsafe { RasHangUpW(handle) == 0 }
    }

    pub fn network_adapters() -> Vec<super::NetworkAdapter> {
        use windows::Win32::Foundation::ERROR_BUFFER_OVERFLOW;
        use windows::Win32::NetworkManagement::IpHelper::{
            GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses,
            IP_ADAPTER_ADDRESSES_LH,
        };
        use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
        use windows::Win32::Networking::WinSock::AF_UNSPEC;

        let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        let mut bytes = 16 * 1024u32;
        // The list can grow between asking its size and reading it, so try a few times.
        for _ in 0..3 {
            // u64s keep the buffer aligned for the structures Windows writes into it.
            let mut buffer = vec![0u64; (bytes as usize).div_ceil(8)];
            let first = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
            // SAFETY: `buffer` holds `bytes` bytes; Windows says so if that is too few.
            let status = unsafe { GetAdaptersAddresses(u32::from(AF_UNSPEC.0), flags, None, Some(first), &mut bytes) };
            if status == ERROR_BUFFER_OVERFLOW.0 {
                continue;
            }
            if status != 0 {
                return Vec::new();
            }
            let mut adapters = Vec::new();
            let mut next = first.cast_const();
            while !next.is_null() {
                // SAFETY: each entry, and the list it points to next, is inside `buffer`.
                let adapter = unsafe { &*next };
                let text = |text: windows::core::PWSTR| {
                    // SAFETY: Windows fills the names in with null-terminated text.
                    (!text.is_null()).then(|| unsafe { text.to_string() }.unwrap_or_default())
                };
                let name = text(adapter.FriendlyName).unwrap_or_default();
                let description = text(adapter.Description).unwrap_or_default();
                let connected = adapter.OperStatus == IfOperStatusUp && addresses(adapter).any(super::carries_traffic);
                adapters.push(super::NetworkAdapter {
                    name,
                    description,
                    kind: adapter.IfType,
                    connected,
                });
                next = adapter.Next;
            }
            return adapters;
        }
        Vec::new()
    }

    /// The IPv4 and IPv6 addresses of an adapter from GetAdaptersAddresses.
    fn addresses(
        adapter: &windows::Win32::NetworkManagement::IpHelper::IP_ADAPTER_ADDRESSES_LH,
    ) -> impl Iterator<Item = std::net::IpAddr> + '_ {
        use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6, SOCKADDR_IN, SOCKADDR_IN6};
        let mut next = adapter.FirstUnicastAddress.cast_const();
        std::iter::from_fn(move || {
            while !next.is_null() {
                // SAFETY: the list lives in the same buffer as the adapter.
                let entry = unsafe { &*next };
                next = entry.Next;
                let socket = entry.Address.lpSockaddr;
                if socket.is_null() {
                    continue;
                }
                // SAFETY: lpSockaddr points to a socket address of the family it names, and
                // iSockaddrLength says how long it is.
                let family = unsafe { (*socket).sa_family };
                let length = entry.Address.iSockaddrLength as usize;
                if family == AF_INET && length >= size_of::<SOCKADDR_IN>() {
                    // SAFETY: an AF_INET address is a SOCKADDR_IN, as long as checked above.
                    let bytes = unsafe { (*socket.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr }.to_ne_bytes();
                    return Some(std::net::IpAddr::from(bytes));
                }
                if family == AF_INET6 && length >= size_of::<SOCKADDR_IN6>() {
                    // SAFETY: an AF_INET6 address is a SOCKADDR_IN6, as long as checked above.
                    let bytes = unsafe { (*socket.cast::<SOCKADDR_IN6>()).sin6_addr.u.Byte };
                    return Some(std::net::IpAddr::from(bytes));
                }
            }
            None
        })
    }

    pub fn lock() -> std::io::Result<()> {
        // SAFETY: no arguments.
        unsafe { LockWorkStation() }.map_err(|_| std::io::Error::last_os_error())
    }
}

#[cfg(test)]
mod tests {
    use super::desktop_ids;

    #[test]
    fn the_virtual_desktops_windows_lists_are_read_as_written() {
        // {aa509086-5ca9-4c25-8f95-589d3c07b48a}, as Windows lays it out in memory.
        let mut list = vec![
            0x86, 0x90, 0x50, 0xaa, 0xa9, 0x5c, 0x25, 0x4c, 0x8f, 0x95, 0x58, 0x9d, 0x3c, 0x07, 0xb4, 0x8a,
        ];
        list.extend([0; 16]);
        list.extend([1, 0, 0, 0, 2, 0, 3, 0, 4, 5, 6, 7, 8, 9, 10, 11]);
        list.extend([0xff; 5]);
        assert_eq!(
            desktop_ids(&list),
            vec![
                0xaa50_9086_5ca9_4c25_8f95_589d_3c07_b48a,
                0x0000_0001_0002_0003_0405_0607_0809_0a0b
            ]
        );
        assert!(desktop_ids(&[]).is_empty());
    }
}
