//! Safety rules every task follows, whoever wrote it. The full list is in the task
//! library's "Safety rules for every task".
//!
//! - [`NeverTouch`]: areas Handyman never deletes in, such as `C:\Windows` and
//!   `Program Files`, plus the user's own never-touch list.
//! - [`big_change`]: a run that would remove much more than usual stops and asks.
//! - [`still_being_written`] and [`is_partial_download`]: files that are still changing
//!   are left alone.
//! - [`is_cloud_placeholder`] and [`cloud_folder`]: OneDrive files that aren't on this PC
//!   are never opened, so a scan never starts a download.
//!
//! This crate does not depend on Tauri, so it can be tested on its own and reused by a
//! command-line runner later.

use std::fs::Metadata;
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::{Duration, SystemTime};

use handyman_win::KnownFolder;

/// A file changed more recently than this may still be being written.
pub const STILL_WRITING: Duration = Duration::from_secs(2 * 60);

/// Endings browsers and download tools give files they haven't finished.
pub const PARTIAL_DOWNLOADS: &[&str] = &["crdownload", "part", "partial", "download", "tmp"];

const GB: u64 = 1024 * 1024 * 1024;

/// A run that would remove more than this always stops and asks.
pub const BIG_CHANGE_LIMIT: u64 = 20 * GB;

/// A run that would remove this many times what the last run did stops and asks.
pub const BIG_CHANGE_FACTOR: u64 = 5;

/// Below this, a run is never "much more than usual": going from 50 MB to 300 MB of
/// Temp files is normal and not worth a question.
pub const BIG_CHANGE_FLOOR: u64 = GB;

/// The areas Handyman never deletes in. Build it with [`NeverTouch::this_pc`] in the app,
/// or from [`NeverTouch::empty`] in tests. Paths are compared without regard to case, as
/// Windows does.
#[derive(Debug, Clone, Default)]
pub struct NeverTouch {
    areas: Vec<Area>,
}

#[derive(Debug, Clone)]
struct Area {
    key: Vec<String>,
    shown: PathBuf,
    kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Nothing inside it, and nothing that holds it.
    System,
    /// Inside a system area, but things in it may go.
    Exception,
    /// The folder itself, and anything that holds it, stay. Things inside may go.
    Folder,
    /// On the user's never-touch list: it, everything inside, and anything that holds it.
    Listed,
    /// The user put it back with Undo: like the list, without them adding it.
    PutBack,
}

impl NeverTouch {
    /// Only the rules that need no folders: drive roots and paths that aren't full paths.
    pub fn empty() -> Self {
        Self::default()
    }

    /// The rules for this PC: Windows' own folders, the user folder and its main folders,
    /// the Temp folder itself, OneDrive, and the user's never-touch list.
    pub fn this_pc(list: &[PathBuf]) -> Self {
        let mut rules = Self::empty();

        #[cfg(windows)]
        {
            let env = |name: &str| std::env::var_os(name).map(PathBuf::from);
            let windows = env("SystemRoot")
                .or_else(|| env("windir"))
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
            rules = rules.except(windows.join("Temp")).system(windows);
            for name in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "ProgramData"] {
                if let Some(path) = env(name) {
                    rules = rules.system(path);
                }
            }
        }
        #[cfg(not(windows))]
        for path in [
            "/bin", "/boot", "/dev", "/etc", "/lib", "/lib64", "/proc", "/sbin", "/sys", "/usr",
        ] {
            rules = rules.system(path);
        }

        for folder in [
            KnownFolder::Profile,
            KnownFolder::Desktop,
            KnownFolder::Documents,
            KnownFolder::Downloads,
            KnownFolder::Pictures,
            KnownFolder::Screenshots,
        ] {
            if let Some(path) = handyman_win::known_folder(folder) {
                rules = rules.folder(path);
            }
        }
        rules = rules.folder(std::env::temp_dir());
        for root in cloud_roots() {
            rules = rules.folder(root);
        }
        for path in list {
            rules = rules.listed(path);
        }
        rules
    }

    /// Never delete inside `path`, or anything that holds it.
    pub fn system(self, path: impl Into<PathBuf>) -> Self {
        self.with(path.into(), Kind::System)
    }

    /// Things inside `path` may go, even though a system area holds it.
    pub fn except(self, path: impl Into<PathBuf>) -> Self {
        self.with(path.into(), Kind::Exception)
    }

    /// Never delete `path` itself, or anything that holds it. Things inside may go.
    pub fn folder(self, path: impl Into<PathBuf>) -> Self {
        self.with(path.into(), Kind::Folder)
    }

    /// On the user's never-touch list: never delete it, anything inside it, or anything
    /// that holds it.
    pub fn listed(self, path: impl Into<PathBuf>) -> Self {
        self.with(path.into(), Kind::Listed)
    }

    /// The user put it back where it was with Undo, so tasks leave it there: never move or
    /// delete it, anything inside it, or anything that holds it.
    pub fn put_back(self, path: impl Into<PathBuf>) -> Self {
        self.with(path.into(), Kind::PutBack)
    }

    /// The user's own entries: the never-touch list and what Undo put back. For work
    /// done by another copy of Handyman, such as one running as administrator, which
    /// makes its rules again from these.
    pub fn users_entries(&self) -> Vec<PathBuf> {
        self.areas
            .iter()
            .filter(|area| matches!(area.kind, Kind::Listed | Kind::PutBack))
            .map(|area| area.shown.clone())
            .collect()
    }

    fn with(mut self, shown: PathBuf, kind: Kind) -> Self {
        if let Some(key) = key(&shown) {
            self.areas.push(Area { key, shown, kind });
        }
        self
    }

    /// Whether Handyman may delete or move `path`. `Err` says why not, in plain words.
    pub fn check(&self, path: &Path) -> Result<(), String> {
        let Some(key) = key(path) else {
            return Err("Not a full path, so Handyman can't be sure where it is.".into());
        };
        if path.parent().is_none() || (key.len() <= 1 && has_prefix(path)) {
            return Err("The top of a drive. Handyman never deletes that.".into());
        }

        let inside = |area: &Area| key.len() > area.key.len() && key.starts_with(&area.key);
        let holds = |area: &Area| area.key.len() >= key.len() && area.key.starts_with(&key);
        let excepted = self
            .areas
            .iter()
            .any(|area| area.kind == Kind::Exception && inside(area));

        for area in &self.areas {
            let shown = area.shown.display();
            match area.kind {
                Kind::System if inside(area) && !excepted => {
                    return Err(format!("Inside {shown}, which Handyman never touches."));
                }
                Kind::System | Kind::Exception if holds(area) => {
                    return Err(if area.key.len() == key.len() {
                        format!("Handyman never removes {shown} itself.")
                    } else {
                        format!("Holds {shown}, which Handyman never touches.")
                    });
                }
                Kind::Folder if holds(area) => {
                    return Err(if area.key.len() == key.len() {
                        format!("Handyman never removes {shown} itself, only old things inside it.")
                    } else {
                        format!("Holds {shown}, which Handyman never removes.")
                    });
                }
                Kind::Listed if area.key.len() <= key.len() && key.starts_with(&area.key) => {
                    return Err("On your never-touch list.".into());
                }
                Kind::Listed if holds(area) => {
                    return Err(format!("Holds {shown}, which is on your never-touch list."));
                }
                Kind::PutBack if area.key.len() <= key.len() && key.starts_with(&area.key) => {
                    return Err("You put it back with Undo, so it stays where it is.".into());
                }
                Kind::PutBack if holds(area) => {
                    return Err(format!("Holds {shown}, which you put back with Undo."));
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Whether two full paths name the same place, the way Windows compares them: any case,
/// with or without the `\\?\` long-path form, and ignoring trailing dots and spaces.
pub fn same_path(a: &Path, b: &Path) -> bool {
    matches!((key(a), key(b)), (Some(a), Some(b)) if a == b)
}

/// The full, real path of something that exists, in the plain form people know.
/// `fs::canonicalize` gives Windows' long-path form (`\\?\C:\Users\...`), which nobody
/// wants to read in a preview or type into a list. Rust adds that form back by itself when
/// a path is too long.
pub fn real_path(path: &Path) -> std::io::Result<PathBuf> {
    std::fs::canonicalize(path).map(plain_path)
}

/// Drops the `\\?\` long-path form: `\\?\C:\x` becomes `C:\x` and `\\?\UNC\host\share`
/// becomes `\\host\share`. Other paths stay as they are.
pub fn plain_path(path: PathBuf) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path;
    };
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\")
        && rest.as_bytes().get(1) == Some(&b':')
        && rest.as_bytes()[0].is_ascii_alphabetic()
    {
        return PathBuf::from(rest);
    }
    path
}

/// A path as a list of lowercase parts, for comparing. `None` if it isn't a full path or
/// has `..` in it. Trailing dots and spaces are dropped from each part, because Windows
/// ignores them: `C:\Windows.` is `C:\Windows`.
fn key(path: &Path) -> Option<Vec<String>> {
    if !path.is_absolute() {
        return None;
    }
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => parts.push(prefix_key(prefix.kind())),
            Component::RootDir | Component::CurDir => {}
            Component::ParentDir => return None,
            Component::Normal(part) => {
                parts.push(part.to_string_lossy().trim_end_matches(['.', ' ']).to_lowercase());
            }
        }
    }
    Some(parts)
}

/// `C:` and `\\?\C:` are the same drive; so are `\\host\share` and `\\?\UNC\host\share`.
fn prefix_key(prefix: Prefix<'_>) -> String {
    match prefix {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            format!("{}:", (letter as char).to_ascii_lowercase())
        }
        Prefix::UNC(host, share) | Prefix::VerbatimUNC(host, share) => format!(
            r"\\{}\{}",
            host.to_string_lossy().to_lowercase(),
            share.to_string_lossy().to_lowercase()
        ),
        Prefix::Verbatim(name) | Prefix::DeviceNS(name) => name.to_string_lossy().to_lowercase(),
    }
}

fn has_prefix(path: &Path) -> bool {
    matches!(path.components().next(), Some(Component::Prefix(_)))
}

/// Whether a file changed so recently that it may still be being written. A time in the
/// future counts as recent: the clock may have moved.
pub fn still_being_written(modified: SystemTime, now: SystemTime) -> bool {
    match now.duration_since(modified) {
        Ok(age) => age < STILL_WRITING,
        Err(_) => true,
    }
}

/// Whether a file's name says it is an unfinished download, such as `setup.exe.crdownload`.
pub fn is_partial_download(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| {
        PARTIAL_DOWNLOADS
            .iter()
            .any(|partial| ext.eq_ignore_ascii_case(partial))
    })
}

/// When a file arrived or last changed, whichever is later. On Windows a downloaded file
/// can keep the server's old "modified" date, so the date it was created on this PC
/// counts too. Elsewhere only "modified" is used.
pub fn last_touched(meta: &Metadata) -> Option<SystemTime> {
    let modified = meta.modified().ok();
    #[cfg(windows)]
    let created = meta.created().ok();
    #[cfg(not(windows))]
    let created = None;
    modified.max(created)
}

/// Sets when a file arrived and last changed, as [`last_touched`] reads them. For tests,
/// which need files of a given age.
pub fn backdate(path: &Path, when: SystemTime) -> std::io::Result<()> {
    let times = std::fs::FileTimes::new().set_modified(when);
    #[cfg(windows)]
    let times = {
        use std::os::windows::fs::FileTimesExt;
        times.set_created(when)
    };
    std::fs::File::options().write(true).open(path)?.set_times(times)
}

/// Whether a file is a cloud placeholder whose content isn't on this PC, such as a
/// OneDrive "online-only" file. Reading its metadata is safe; opening it would start a
/// download. Always `false` on other systems.
pub fn is_cloud_placeholder(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const OFFLINE: u32 = 0x1000;
        const RECALL_ON_OPEN: u32 = 0x4_0000;
        const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
        meta.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

/// The OneDrive folders on this PC, from the variables OneDrive sets.
pub fn cloud_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .collect();
    roots.dedup();
    roots
}

/// The cloud folder that holds `path`, if one does. Deleting there deletes in the cloud
/// too, so a task that works there shows a warning.
pub fn cloud_folder<'a>(path: &Path, roots: &'a [PathBuf]) -> Option<&'a Path> {
    let path_key = key(path)?;
    roots
        .iter()
        .find(|root| key(root).is_some_and(|root_key| path_key.starts_with(&root_key)))
        .map(PathBuf::as_path)
}

/// The big-change check. `None` when the run is the usual size; otherwise why it should
/// wait for the user to look at it first. `last_time` is what the last run that changed
/// anything removed.
pub fn big_change(would_remove: u64, last_time: Option<u64>) -> Option<String> {
    if would_remove > BIG_CHANGE_LIMIT {
        return Some(format!(
            "This run would remove {}. That's over 20 GB, so it waits for you to look first.",
            size_text(would_remove)
        ));
    }
    let last = last_time?;
    if would_remove >= BIG_CHANGE_FLOOR && would_remove > last.saturating_mul(BIG_CHANGE_FACTOR) {
        return Some(format!(
            "This run would remove {}, much more than last time ({}), so it waits for you to look first.",
            size_text(would_remove),
            size_text(last)
        ));
    }
    None
}

/// A size in plain words, such as "340 MB" or "1.2 GB". The same as the window shows.
pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    match unit {
        0 if bytes == 1 => "1 byte".to_string(),
        0 => format!("{bytes} bytes"),
        _ if value < 10.0 => format!("{value:.1} {}", UNITS[unit]),
        _ => format!("{value:.0} {}", UNITS[unit]),
    }
}

/// Expands `%NAME%` variables, such as `%USERPROFILE%\ShareX\Screenshots`. Unknown names
/// stay as they are.
pub fn expand_vars(folder: &str) -> PathBuf {
    let mut out = String::new();
    let mut rest = folder.trim();
    while let Some(start) = rest.find('%') {
        let Some(len) = rest[start + 1..].find('%') else {
            break;
        };
        let name = &rest[start + 1..start + 1 + len];
        out.push_str(&rest[..start]);
        match std::env::var(name) {
            Ok(value) if !name.is_empty() => out.push_str(&value),
            _ => out.push_str(&rest[start..start + len + 2]),
        }
        rest = &rest[start + len + 2..];
    }
    out.push_str(rest);
    PathBuf::from(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unix-style paths, so the tests read the same on every system.
    fn rules() -> NeverTouch {
        NeverTouch::empty()
            .except("/c/Windows/Temp")
            .system("/c/Windows")
            .system("/c/Program Files")
            .folder("/c/Users/sam")
            .folder("/c/Users/sam/Downloads")
            .listed("/d/Photos")
    }

    fn ok(path: &str) -> bool {
        rules().check(Path::new(path)).is_ok()
    }

    #[cfg(not(windows))]
    #[test]
    fn system_areas_are_off_limits_except_windows_temp() {
        assert!(!ok("/c/Windows/System32/drivers"));
        assert!(!ok("/c/WINDOWS/notepad.exe"), "case doesn't matter");
        assert!(!ok("/c/Windows./notepad.exe"), "trailing dots don't matter");
        assert!(!ok("/c/Program Files/App/app.exe"));
        assert!(ok("/c/Windows/Temp/old.log"));
        assert!(!ok("/c/Windows/Temp"), "the Temp folder itself stays");
        assert!(!ok("/c/Windows"));
    }

    #[cfg(not(windows))]
    #[test]
    fn nothing_that_holds_a_protected_folder() {
        assert!(!ok("/c/Users"), "holds the user folder");
        assert!(!ok("/c"), "holds Windows");
        assert!(!ok("/d"), "holds a listed folder");
    }

    #[cfg(not(windows))]
    #[test]
    fn the_user_folder_and_its_main_folders_stay_but_their_contents_may_go() {
        assert!(!ok("/c/Users/sam"));
        assert!(!ok("/c/Users/sam/Downloads"));
        assert!(ok("/c/Users/sam/Downloads/setup.exe"));
        assert!(ok("/c/Users/sam/AppData/Local/Temp/x"));
    }

    #[cfg(not(windows))]
    #[test]
    fn things_put_back_with_undo_stay() {
        let rules = NeverTouch::empty().put_back("/d/Downloads/report.pdf");
        assert_eq!(
            rules.check(Path::new("/d/downloads/REPORT.pdf")),
            Err("You put it back with Undo, so it stays where it is.".into())
        );
        assert!(rules.check(Path::new("/d/Downloads/other.pdf")).is_ok());
        assert!(rules.check(Path::new("/d/Downloads")).is_err(), "it holds the file");
    }

    #[cfg(not(windows))]
    #[test]
    fn the_never_touch_list_covers_the_folder_and_everything_in_it() {
        assert!(!ok("/d/Photos"));
        assert!(!ok("/d/photos/2026/beach.jpg"));
        assert!(ok("/d/Photos-old/beach.jpg"), "a different folder that starts the same");
        assert_eq!(
            rules().check(Path::new("/d/Photos/a.jpg")),
            Err("On your never-touch list.".into())
        );
    }

    #[test]
    fn drive_roots_relative_paths_and_dot_dot_are_refused() {
        assert!(!ok("/"));
        assert!(!ok("relative/path"));
        assert!(!ok("/c/Users/sam/Downloads/../../../Windows"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths() {
        let rules = NeverTouch::empty()
            .except(r"C:\Windows\Temp")
            .system(r"C:\Windows")
            .folder(r"C:\Users\sam")
            .listed(r"D:\Photos");
        let ok = |path: &str| rules.check(Path::new(path)).is_ok();
        assert!(!ok(r"C:\"));
        assert!(!ok(r"\\?\D:\"));
        assert!(!ok(r"\\?\C:\Windows\System32"), "long-path form");
        assert!(!ok(r"c:\windows\system32"));
        assert!(!ok(r"C:\Windows.\notepad.exe"), "trailing dots don't matter");
        assert!(ok(r"C:\Windows\Temp\old.log"));
        assert!(!ok(r"C:\Windows\Temp"));
        assert!(ok(r"\\?\C:\Users\sam\AppData\Local\Temp\x"));
        assert!(!ok(r"\\?\c:\users\SAM"));
        assert!(!ok(r"C:\Users"));
        assert!(!ok(r"d:\photos\beach.jpg"));
        assert!(ok(r"D:\Photos-old\beach.jpg"));
    }

    #[test]
    fn this_pc_protects_the_user_folder_and_temp_itself() {
        let rules = NeverTouch::this_pc(&[]);
        let home = handyman_win::known_folder(KnownFolder::Profile).unwrap();
        assert!(rules.check(&home).is_err());
        assert!(rules.check(&std::env::temp_dir()).is_err());
        assert!(rules.check(&std::env::temp_dir().join("old.log")).is_ok());
    }

    #[test]
    fn recent_files_are_still_being_written() {
        let now = SystemTime::now();
        assert!(still_being_written(now - Duration::from_secs(30), now));
        assert!(
            still_being_written(now + Duration::from_secs(30), now),
            "future times count"
        );
        assert!(!still_being_written(now - Duration::from_secs(5 * 60), now));
    }

    #[test]
    fn partial_downloads_are_recognised() {
        assert!(is_partial_download(Path::new("setup.exe.crdownload")));
        assert!(is_partial_download(Path::new("video.PART")));
        assert!(!is_partial_download(Path::new("setup.exe")));
        assert!(!is_partial_download(Path::new("partial")));
    }

    #[test]
    fn long_path_forms_read_plainly() {
        assert_eq!(plain_path(r"\\?\C:\Users\sam".into()), PathBuf::from(r"C:\Users\sam"));
        assert_eq!(
            plain_path(r"\\?\UNC\nas\share\x".into()),
            PathBuf::from(r"\\nas\share\x")
        );
        assert_eq!(plain_path(r"\\?\Volume{1}\x".into()), PathBuf::from(r"\\?\Volume{1}\x"));
        assert_eq!(plain_path("/home/sam".into()), PathBuf::from("/home/sam"));
    }

    #[test]
    #[cfg(windows)]
    fn the_same_place_any_way_it_is_written() {
        assert!(same_path(Path::new(r"C:\Photos"), Path::new(r"\\?\c:\photos\")));
        assert!(!same_path(Path::new(r"C:\Photos"), Path::new(r"C:\Photos\2024")));
    }

    #[cfg(not(windows))]
    #[test]
    fn cloud_folders_are_found() {
        let roots = vec![PathBuf::from("/c/Users/sam/OneDrive")];
        assert!(cloud_folder(Path::new("/c/Users/sam/onedrive/Pictures/a.png"), &roots).is_some());
        assert!(cloud_folder(Path::new("/c/Users/sam/Pictures/a.png"), &roots).is_none());
    }

    #[test]
    fn big_changes_wait() {
        assert!(big_change(25 * GB, None).is_some(), "over 20 GB always asks");
        assert!(big_change(2 * GB, None).is_none(), "no last run to compare with");
        assert!(big_change(6 * GB, Some(GB)).is_some(), "more than 5 times last time");
        assert!(big_change(4 * GB, Some(GB)).is_none());
        assert!(big_change(300 << 20, Some(50 << 20)).is_none(), "small runs never ask");
        assert!(big_change(2 * GB, Some(0)).is_some());
        assert_eq!(
            big_change(6 * GB, Some(GB)).unwrap(),
            "This run would remove 6.0 GB, much more than last time (1.0 GB), so it waits for you to look first."
        );
    }

    #[test]
    fn sizes_read_plainly() {
        assert_eq!(size_text(1), "1 byte");
        assert_eq!(size_text(512), "512 bytes");
        assert_eq!(size_text(1536), "1.5 KB");
        assert_eq!(size_text(340 * 1024 * 1024), "340 MB");
        assert_eq!(size_text(1_288_490_189), "1.2 GB");
    }
}
