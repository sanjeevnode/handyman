//! Low-level operations every module shares: delete, move, rename, send to the Recycle Bin,
//! close apps, power actions and running a command. Modules decide *what* to do; this crate
//! does it carefully, the same way everywhere.
//!
//! Built from phase 2 of the plan: [`delete_forever`] and the [`RecycleBin`]. This crate
//! does not depend on Tauri.
//!
//! Long paths: Rust's file functions add Windows' `\\?\` long-path form by themselves when
//! a path is too long, so deep `node_modules` folders delete like any other.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use handyman_safety::last_touched;

mod recycle;

pub use recycle::{BinItem, FolderBin, RecycleBin, SystemRecycleBin};

/// How a permanent delete went.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Removal {
    /// Disk space given back.
    pub freed: u64,
    /// It was gone before Handyman got to it.
    pub already_gone: bool,
    /// Files and folders that stayed, such as ones another program has open.
    pub left: u64,
    /// Why the first of them stayed, in plain words.
    pub why_left: Option<String>,
    /// It stopped part-way because it was asked to.
    pub stopped: bool,
}

impl Removal {
    /// Everything went.
    pub fn complete(&self) -> bool {
        self.left == 0 && !self.stopped
    }

    fn leave(&mut self, path: &Path, why: impl FnOnce(&Path) -> String) {
        self.left += 1;
        if self.why_left.is_none() {
            self.why_left = Some(why(path));
        }
    }
}

/// Deletes a file or folder for good. Only for things the computer can make again, such
/// as temp files and build folders: the user's own files go to the [`RecycleBin`].
///
/// - Links and junctions are removed as links. What they point to is never touched.
/// - Read-only files and folders have that flag cleared first.
/// - Files another program has open stay, and the rest of the folder still goes.
/// - Files that arrived or changed after `keep_newer_than` stay: they changed after the
///   preview was made.
/// - `stop` is checked between files.
pub fn delete_forever(path: &Path, keep_newer_than: Option<SystemTime>, stop: &dyn Fn() -> bool) -> Removal {
    let mut removal = Removal::default();
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            remove(path, &meta, keep_newer_than, stop, &mut removal);
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => removal.already_gone = true,
        Err(err) => removal.leave(path, |path| plain_error(&err, path)),
    }
    removal
}

/// Removes one entry. Returns whether it is gone.
fn remove(
    path: &Path,
    meta: &fs::Metadata,
    keep_newer_than: Option<SystemTime>,
    stop: &dyn Fn() -> bool,
    removal: &mut Removal,
) -> bool {
    if meta.file_type().is_symlink() {
        return finish(remove_link(path), path, removal, 0);
    }
    if !meta.is_dir() {
        if let Some(cutoff) = keep_newer_than
            && last_touched(meta).is_some_and(|when| when > cutoff)
        {
            removal.leave(path, |_| "It changed after the preview, so it was left.".into());
            return false;
        }
        let result = retry_writable(path, meta, || fs::remove_file(path));
        return finish(result, path, removal, meta.len());
    }

    if meta.permissions().readonly() {
        let _ = make_writable(path, meta);
    }
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(err) => {
            removal.leave(path, |path| plain_error(&err, path));
            return false;
        }
    };
    let mut all_gone = true;
    for entry in entries {
        if removal.stopped || stop() {
            removal.stopped = true;
            return false;
        }
        match entry.and_then(|entry| Ok((entry.path(), entry.metadata()?))) {
            Ok((child, child_meta)) => all_gone &= remove(&child, &child_meta, keep_newer_than, stop, removal),
            Err(err) => {
                removal.leave(path, |path| plain_error(&err, path));
                all_gone = false;
            }
        }
    }
    if !all_gone {
        return false;
    }
    let result = retry_writable(path, meta, || fs::remove_dir(path));
    finish(result, path, removal, 0)
}

fn finish(result: io::Result<()>, path: &Path, removal: &mut Removal, bytes: u64) -> bool {
    match result {
        Ok(()) => {
            removal.freed += bytes;
            true
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => true,
        Err(err) => {
            removal.leave(path, |path| plain_error(&err, path));
            false
        }
    }
}

/// Removes a symbolic link or junction itself, never what it points to. On Windows a link
/// to a folder is removed like an empty folder; anything else like a file.
fn remove_link(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(file_err) => fs::remove_dir(path).map_err(|_| file_err),
    }
}

/// Runs `op`, and if Windows refused because of the read-only flag, clears it and tries once more.
fn retry_writable(path: &Path, meta: &fs::Metadata, op: impl Fn() -> io::Result<()>) -> io::Result<()> {
    match op() {
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied && meta.permissions().readonly() => {
            make_writable(path, meta)?;
            op()
        }
        result => result,
    }
}

/// Clears the read-only flag. On Windows that is the file attribute; elsewhere it gives the
/// owner write permission, and nobody else.
fn make_writable(path: &Path, meta: &fs::Metadata) -> io::Result<()> {
    let mut permissions = meta.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        permissions.set_mode(permissions.mode() | 0o200);
    }
    #[cfg(not(unix))]
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(path, permissions)
}

/// Where a file called like `to` can go without replacing anything: `to` itself when
/// nothing is there, otherwise the first free `name (2).ext`, `name (3).ext` and so on.
pub fn free_name(to: &Path) -> PathBuf {
    if fs::symlink_metadata(to).is_err() {
        return to.to_path_buf();
    }
    let stem = to.file_stem().unwrap_or_default().to_string_lossy();
    let ext = to
        .extension()
        .map(|ext| format!(".{}", ext.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|n| to.with_file_name(format!("{stem} ({n}){ext}")))
        .find(|candidate| fs::symlink_metadata(candidate).is_err())
        .expect("some number is free")
}

/// Moves a file to `to`, making the folder it goes into. Never replaces anything: when a
/// file of that name is there, a number is added, as in `report (2).pdf`. Across drives the
/// file is copied and then the original deleted. Returns where it ended up.
pub fn move_file(from: &Path, to: &Path) -> io::Result<PathBuf> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    // Another file can arrive between finding a free name and moving, so try again.
    for _ in 0..20 {
        let target = free_name(to);
        match handyman_win::move_no_replace(from, &target) {
            Ok(()) => return Ok(target),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "no free name for it"))
}

/// A failed move in plain words. For a file in use it asks Windows which app has it open.
pub fn move_error(err: &io::Error, path: &Path) -> String {
    if in_use(err) {
        return plain_error(err, path).replace("so it was left", "so it stayed");
    }
    match err.kind() {
        io::ErrorKind::NotFound => "It was already gone.".into(),
        io::ErrorKind::PermissionDenied => "Windows refused access, so it stayed.".into(),
        _ => format!("Couldn't move it: {err}."),
    }
}

/// Windows' "file in use" errors: another program has it open, or has part of it locked.
const SHARING_VIOLATION: i32 = 32;
const LOCK_VIOLATION: i32 = 33;

/// Whether an error means another program has the file open.
pub fn in_use(err: &io::Error) -> bool {
    cfg!(windows) && matches!(err.raw_os_error(), Some(SHARING_VIOLATION | LOCK_VIOLATION))
}

/// An error in plain words, for the activity log and the preview. For a file in use it
/// asks Windows which app has it open.
pub fn plain_error(err: &io::Error, path: &Path) -> String {
    if in_use(err) {
        return match handyman_win::who_is_using(path).as_slice() {
            [] => "In use by another program, so it was left.".into(),
            [app] => format!("In use by {app}, so it was left."),
            [first, rest @ ..] => format!("In use by {first} and {} more, so it was left.", rest.len()),
        };
    }
    match err.kind() {
        io::ErrorKind::NotFound => "It was already gone.".into(),
        io::ErrorKind::PermissionDenied => "Windows refused access, so it was left.".into(),
        _ => format!("Couldn't remove it: {err}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn moves_never_replace_and_add_a_number() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("report.pdf"), "new").unwrap();
        fs::create_dir_all(root.join("Documents")).unwrap();
        fs::write(root.join("Documents/report.pdf"), "old").unwrap();
        fs::write(root.join("Documents/report (2).pdf"), "older").unwrap();

        let to = move_file(&root.join("report.pdf"), &root.join("Documents/report.pdf")).unwrap();
        assert_eq!(to, root.join("Documents/report (3).pdf"));
        assert_eq!(fs::read_to_string(&to).unwrap(), "new");
        assert_eq!(fs::read_to_string(root.join("Documents/report.pdf")).unwrap(), "old");
        assert!(!root.join("report.pdf").exists());

        // The folder it goes into is made.
        fs::write(root.join("song.mp3"), "la").unwrap();
        let to = move_file(&root.join("song.mp3"), &root.join("Audio/song.mp3")).unwrap();
        assert_eq!(to, root.join("Audio/song.mp3"));

        // No extension.
        fs::write(root.join("README"), "a").unwrap();
        fs::write(root.join("Audio/README"), "b").unwrap();
        assert_eq!(free_name(&root.join("Audio/README")), root.join("Audio/README (2)"));
    }

    fn never() -> impl Fn() -> bool {
        || false
    }

    fn tree(root: &Path) {
        fs::create_dir_all(root.join("a/b/c")).unwrap();
        fs::write(root.join("a/one.bin"), vec![0u8; 100]).unwrap();
        fs::write(root.join("a/b/two.bin"), vec![0u8; 50]).unwrap();
        fs::write(root.join("a/b/c/three.bin"), vec![0u8; 25]).unwrap();
    }

    #[test]
    fn deletes_a_folder_and_counts_what_it_freed() {
        let dir = tempfile::tempdir().unwrap();
        tree(dir.path());
        let removal = delete_forever(&dir.path().join("a"), None, &never());
        assert!(removal.complete());
        assert_eq!(removal.freed, 175);
        assert!(!dir.path().join("a").exists());
    }

    #[test]
    fn deletes_a_single_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("x.tmp"), vec![0u8; 10]).unwrap();
        let removal = delete_forever(&dir.path().join("x.tmp"), None, &never());
        assert_eq!((removal.freed, removal.complete()), (10, true));
    }

    #[test]
    fn a_missing_item_was_already_gone() {
        let dir = tempfile::tempdir().unwrap();
        let removal = delete_forever(&dir.path().join("gone"), None, &never());
        assert!(removal.already_gone);
    }

    #[test]
    fn read_only_files_and_folders_go_too() {
        let dir = tempfile::tempdir().unwrap();
        tree(dir.path());
        for path in ["a/one.bin", "a/b"] {
            let path = dir.path().join(path);
            let mut permissions = fs::metadata(&path).unwrap().permissions();
            permissions.set_readonly(true);
            fs::set_permissions(&path, permissions).unwrap();
        }
        let removal = delete_forever(&dir.path().join("a"), None, &never());
        assert!(removal.complete(), "{removal:?}");
        assert!(!dir.path().join("a").exists());
    }

    #[test]
    fn files_that_changed_after_the_preview_stay() {
        let dir = tempfile::tempdir().unwrap();
        tree(dir.path());
        let preview_time = SystemTime::now() - Duration::from_secs(3600);
        for path in ["a/one.bin", "a/b/c/three.bin"] {
            handyman_safety::backdate(&dir.path().join(path), preview_time - Duration::from_secs(60)).unwrap();
        }
        let removal = delete_forever(&dir.path().join("a"), Some(preview_time), &never());
        assert_eq!(removal.left, 1);
        assert_eq!(removal.freed, 125);
        assert!(dir.path().join("a/b/two.bin").exists(), "it changed after the preview");
        assert!(!dir.path().join("a/one.bin").exists());
        assert!(
            removal.why_left.unwrap().contains("changed after the preview"),
            "says why it stayed"
        );
    }

    #[test]
    fn stop_ends_part_way() {
        let dir = tempfile::tempdir().unwrap();
        tree(dir.path());
        let removal = delete_forever(&dir.path().join("a"), None, &|| true);
        assert!(removal.stopped);
        assert!(dir.path().join("a").exists());
    }

    #[cfg(unix)]
    #[test]
    fn links_are_removed_as_links_and_their_targets_stay() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("precious.txt"), "keep me").unwrap();
        fs::create_dir(dir.path().join("a")).unwrap();
        std::os::unix::fs::symlink(&outside, dir.path().join("a/link-to-folder")).unwrap();
        std::os::unix::fs::symlink(outside.join("precious.txt"), dir.path().join("a/link-to-file")).unwrap();

        let removal = delete_forever(&dir.path().join("a"), None, &never());
        assert!(removal.complete(), "{removal:?}");
        assert!(!dir.path().join("a").exists());
        assert_eq!(fs::read_to_string(outside.join("precious.txt")).unwrap(), "keep me");

        std::os::unix::fs::symlink(&outside, dir.path().join("lone-link")).unwrap();
        assert!(delete_forever(&dir.path().join("lone-link"), None, &never()).complete());
        assert!(outside.join("precious.txt").exists());
    }

    #[cfg(windows)]
    #[test]
    fn links_are_removed_as_links_and_their_targets_stay() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("precious.txt"), "keep me").unwrap();
        fs::create_dir(dir.path().join("a")).unwrap();
        // A junction needs no special rights, unlike a symbolic link.
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(dir.path().join("a").join("junction"))
            .arg(&outside)
            .output()
            .unwrap();
        assert!(status.status.success(), "mklink /J failed: {status:?}");

        let removal = delete_forever(&dir.path().join("a"), None, &never());
        assert!(removal.complete(), "{removal:?}");
        assert!(!dir.path().join("a").exists());
        assert_eq!(fs::read_to_string(outside.join("precious.txt")).unwrap(), "keep me");
    }

    #[cfg(windows)]
    #[test]
    fn files_in_use_stay_and_the_rest_goes() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        tree(dir.path());
        // Opened with no sharing, as an editor might.
        let _held = fs::File::options()
            .read(true)
            .share_mode(0)
            .open(dir.path().join("a/b/two.bin"))
            .unwrap();
        let removal = delete_forever(&dir.path().join("a"), None, &never());
        assert_eq!(removal.left, 1);
        assert_eq!(removal.freed, 125);
        assert!(removal.why_left.unwrap().starts_with("In use by"));
        assert!(dir.path().join("a/b/two.bin").exists());
        assert!(!dir.path().join("a/one.bin").exists());
    }

    #[test]
    fn errors_read_plainly() {
        let gone = io::Error::from(io::ErrorKind::NotFound);
        assert_eq!(plain_error(&gone, Path::new("x")), "It was already gone.");
        let denied = io::Error::from(io::ErrorKind::PermissionDenied);
        assert_eq!(
            plain_error(&denied, Path::new("x")),
            "Windows refused access, so it was left."
        );
    }
}
