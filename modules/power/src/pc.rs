//! The PC as the power module sees it: open apps, running programs, VPNs and power. The
//! real one calls Windows; tests use a pretend PC.

use std::path::{Path, PathBuf};
use std::time::Duration;

pub use handyman_win::{NetworkAdapter, OpenApp, PowerOff, Program};

pub trait Pc: Send + Sync {
    fn open_apps(&self) -> Vec<OpenApp>;
    fn ask_to_close(&self, windows: &[isize]);
    fn still_open(&self, windows: &[isize]) -> Vec<isize>;
    fn programs(&self) -> Vec<Program>;
    fn ask_program_to_close(&self, pid: u32);
    fn is_running(&self, pid: u32) -> bool;
    fn force_close(&self, pid: u32) -> std::io::Result<()>;
    /// A program's own name from its file, such as "Slack" for slack.exe.
    fn program_name(&self, path: &Path) -> Option<String>;
    /// Windows' own VPN connections, by name.
    fn vpn_connections(&self) -> Vec<String>;
    fn disconnect_vpn(&self, name: &str) -> bool;
    fn network_adapters(&self) -> Vec<NetworkAdapter>;
    /// Runs a program quietly and waits up to `limit`. Whether it ended well.
    fn run(&self, program: &Path, args: &[&str], limit: Duration) -> std::io::Result<bool>;
    /// Runs a program quietly and returns what it printed, or `None` if it took longer
    /// than `limit`.
    fn run_for_output(&self, program: &Path, args: &[&str], limit: Duration) -> std::io::Result<Option<String>>;
    /// Keeps a note across restarts, such as "Handyman turned Netskope off", or drops it.
    fn remember(&self, note: &str, keep: bool);
    fn remembers(&self, note: &str) -> bool;
    fn exists(&self, path: &Path) -> bool;
    fn power_off(&self, how: PowerOff) -> std::io::Result<()>;
    fn suspend(&self, hibernate: bool) -> std::io::Result<()>;
    fn can_hibernate(&self) -> bool;
    fn lock(&self) -> std::io::Result<()>;
    /// How long to wait between looks while apps close. Short in tests.
    fn tick(&self) -> Duration {
        Duration::from_millis(250)
    }
}

/// This PC.
pub struct ThisPc;

impl Pc for ThisPc {
    fn open_apps(&self) -> Vec<OpenApp> {
        handyman_win::open_apps()
    }
    fn ask_to_close(&self, windows: &[isize]) {
        handyman_win::ask_to_close(windows);
    }
    fn still_open(&self, windows: &[isize]) -> Vec<isize> {
        handyman_win::still_open(windows)
    }
    fn programs(&self) -> Vec<Program> {
        handyman_win::programs()
    }
    fn ask_program_to_close(&self, pid: u32) {
        handyman_win::ask_program_to_close(pid);
    }
    fn is_running(&self, pid: u32) -> bool {
        handyman_win::is_running(pid)
    }
    fn force_close(&self, pid: u32) -> std::io::Result<()> {
        handyman_win::force_close(pid)
    }
    fn program_name(&self, path: &Path) -> Option<String> {
        handyman_win::program_name(path)
    }
    fn vpn_connections(&self) -> Vec<String> {
        handyman_win::vpn_connections()
    }
    fn disconnect_vpn(&self, name: &str) -> bool {
        handyman_win::disconnect_vpn(name)
    }
    fn network_adapters(&self) -> Vec<NetworkAdapter> {
        handyman_win::network_adapters()
    }
    fn run(&self, program: &Path, args: &[&str], limit: Duration) -> std::io::Result<bool> {
        handyman_win::run_quietly(program, args, limit)
    }
    fn run_for_output(&self, program: &Path, args: &[&str], limit: Duration) -> std::io::Result<Option<String>> {
        handyman_win::run_for_output(program, args, limit)
    }
    fn remember(&self, note: &str, keep: bool) {
        // A note that can't be written only means Handyman forgets to turn something back on.
        let file = notes_folder().join(note);
        if keep {
            let _ = std::fs::create_dir_all(notes_folder()).and_then(|()| std::fs::write(&file, b""));
        } else {
            let _ = std::fs::remove_file(&file);
        }
    }
    fn remembers(&self, note: &str) -> bool {
        notes_folder().join(note).exists()
    }
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }
    fn power_off(&self, how: PowerOff) -> std::io::Result<()> {
        handyman_win::power_off(how)
    }
    fn suspend(&self, hibernate: bool) -> std::io::Result<()> {
        handyman_win::suspend(hibernate)
    }
    fn can_hibernate(&self) -> bool {
        handyman_win::can_hibernate()
    }
    fn lock(&self) -> std::io::Result<()> {
        handyman_win::lock()
    }
}

/// A folder from an environment variable, such as `ProgramFiles`, or its usual place.
pub fn env_folder(name: &str, usual: &str) -> PathBuf {
    std::env::var_os(name).map_or_else(|| PathBuf::from(usual), PathBuf::from)
}

static NOTES: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Keeps the power module's notes in this folder, with the rest of Handyman's data. Set
/// once, when Handyman starts.
pub fn keep_notes_in(folder: PathBuf) {
    let _ = NOTES.set(folder);
}

/// Where the power module keeps its notes: the folder the app set, or else Handyman's
/// folder in the user's local app data.
fn notes_folder() -> PathBuf {
    NOTES.get().cloned().unwrap_or_else(|| {
        std::env::var_os("LOCALAPPDATA")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join("com.sanjeevnode.handyman")
            .join("notes")
    })
}
