//! Fast folder scanning: sizes, the newest change in a folder, and (from phase 3)
//! project detection.
//!
//! Links are never followed: a symbolic link or junction counts as one item of no size,
//! so a scan never wanders outside the folder it was given. Cloud placeholders are
//! counted but never opened, so a scan never starts a download.
//!
//! This crate does not depend on Tauri, so it can be tested on its own and reused by a
//! command-line runner later.

use std::fs;
use std::path::Path;
use std::time::SystemTime;

use handyman_safety::{is_cloud_placeholder, last_touched};

/// What a scan of a file or folder found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Measure {
    /// The size of every file inside, links not followed.
    pub bytes: u64,
    /// How many files.
    pub files: u64,
    /// The latest time anything inside arrived or changed. `None` for an empty folder.
    pub newest: Option<SystemTime>,
    /// Links and junctions found. They are counted, never followed.
    pub links: u64,
    /// Cloud files whose content isn't on this PC.
    pub placeholders: u64,
    /// Folders that couldn't be read, such as ones Windows refused access to.
    pub unreadable: u64,
    /// The scan stopped early because it was asked to.
    pub stopped: bool,
}

impl Measure {
    fn touched(&mut self, when: Option<SystemTime>) {
        self.newest = self.newest.max(when);
    }
}

/// Measures a file or folder. `stop` is checked between entries; when it returns true the
/// scan ends and `stopped` is set.
pub fn measure(path: &Path, stop: &dyn Fn() -> bool) -> Measure {
    let mut found = Measure::default();
    match fs::symlink_metadata(path) {
        Ok(meta) => visit(path, &meta, stop, &mut found),
        Err(_) => found.unreadable += 1,
    }
    found
}

fn visit(path: &Path, meta: &fs::Metadata, stop: &dyn Fn() -> bool, found: &mut Measure) {
    if meta.file_type().is_symlink() {
        found.links += 1;
        found.touched(meta.modified().ok());
        return;
    }
    if !meta.is_dir() {
        found.files += 1;
        found.touched(last_touched(meta));
        if is_cloud_placeholder(meta) {
            found.placeholders += 1;
        } else {
            found.bytes += meta.len();
        }
        return;
    }
    let Ok(entries) = fs::read_dir(path) else {
        found.unreadable += 1;
        return;
    };
    for entry in entries {
        if found.stopped || stop() {
            found.stopped = true;
            return;
        }
        // `DirEntry::metadata` doesn't follow links, and on Windows it costs no extra call.
        match entry.and_then(|entry| Ok((entry.path(), entry.metadata()?))) {
            Ok((child, child_meta)) => visit(&child, &child_meta, stop, found),
            Err(_) => found.unreadable += 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn never() -> impl Fn() -> bool {
        || false
    }

    #[test]
    fn measures_files_and_folders() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("a/b")).unwrap();
        fs::write(dir.path().join("a/one.txt"), vec![0u8; 100]).unwrap();
        fs::write(dir.path().join("a/b/two.txt"), vec![0u8; 50]).unwrap();
        let found = measure(&dir.path().join("a"), &never());
        assert_eq!((found.bytes, found.files), (150, 2));
        assert!(found.newest.is_some());
        assert_eq!(measure(&dir.path().join("a/one.txt"), &never()).bytes, 100);
    }

    #[test]
    fn the_newest_change_inside_counts() {
        let dir = tempfile::tempdir().unwrap();
        let old = SystemTime::now() - Duration::from_secs(10 * 86_400);
        fs::create_dir(dir.path().join("a")).unwrap();
        for name in ["old1", "old2"] {
            let file = dir.path().join("a").join(name);
            fs::write(&file, "x").unwrap();
            handyman_safety::backdate(&file, old).unwrap();
        }
        let found = measure(&dir.path().join("a"), &never());
        assert!(found.newest.unwrap() < SystemTime::now() - Duration::from_secs(9 * 86_400));

        fs::write(dir.path().join("a/new"), "x").unwrap();
        let found = measure(&dir.path().join("a"), &never());
        assert!(found.newest.unwrap() > SystemTime::now() - Duration::from_secs(60));
    }

    #[cfg(unix)]
    #[test]
    fn links_are_counted_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("outside")).unwrap();
        fs::write(dir.path().join("outside/big.bin"), vec![0u8; 1000]).unwrap();
        fs::create_dir(dir.path().join("a")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("outside"), dir.path().join("a/link")).unwrap();
        let found = measure(&dir.path().join("a"), &never());
        assert_eq!((found.bytes, found.links), (0, 1));
    }

    #[test]
    fn stop_ends_the_scan() {
        let dir = tempfile::tempdir().unwrap();
        for n in 0..5 {
            fs::write(dir.path().join(n.to_string()), "x").unwrap();
        }
        let found = measure(dir.path(), &|| true);
        assert!(found.stopped);
        assert_eq!(found.files, 0);
    }

    #[test]
    fn a_missing_path_is_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(measure(&dir.path().join("gone"), &never()).unreadable, 1);
    }
}
