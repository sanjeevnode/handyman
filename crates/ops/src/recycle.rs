//! The Recycle Bin: sending the user's own files there, and emptying it.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use jiff::Timestamp;

use crate::delete_forever;

/// One thing in the Recycle Bin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinItem {
    /// Where it is inside the Recycle Bin. Used to delete it for good.
    pub id: OsString,
    /// Where it was before it was deleted.
    pub original: PathBuf,
    /// When it was deleted.
    pub deleted_at: Timestamp,
    /// Its size. For a folder, the size of everything inside.
    pub bytes: u64,
}

/// The Recycle Bin. [`SystemRecycleBin`] is the real one; [`FolderBin`] stands in for it
/// in tests. Error messages are plain sentences, shown as they are.
pub trait RecycleBin: Send + Sync {
    /// Sends a file or folder to the Recycle Bin, where the user can get it back. Never
    /// deletes it for good instead: something that can't go to the Recycle Bin stays.
    fn send(&self, path: &Path) -> Result<(), String>;

    /// Everything in the Recycle Bin, in no particular order.
    fn list(&self) -> Result<Vec<BinItem>, String>;

    /// Deletes one item from the Recycle Bin for good.
    fn purge(&self, item: &BinItem) -> Result<(), String>;

    /// Puts one item back where it was. Fails, leaving it in the Recycle Bin, when
    /// something else is at that place now.
    fn restore(&self, item: &BinItem) -> Result<(), String>;
}

impl<T: RecycleBin + ?Sized> RecycleBin for std::sync::Arc<T> {
    fn send(&self, path: &Path) -> Result<(), String> {
        (**self).send(path)
    }
    fn list(&self) -> Result<Vec<BinItem>, String> {
        (**self).list()
    }
    fn purge(&self, item: &BinItem) -> Result<(), String> {
        (**self).purge(item)
    }
    fn restore(&self, item: &BinItem) -> Result<(), String> {
        (**self).restore(item)
    }
}

/// This PC's Recycle Bin, through Windows' own file operations (the same as Explorer
/// uses). On Linux it is the desktop's Trash, for development.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemRecycleBin;

impl RecycleBin for SystemRecycleBin {
    fn send(&self, path: &Path) -> Result<(), String> {
        trash::delete(path).map_err(|err| send_error(&err.to_string(), path))
    }

    #[cfg(any(
        windows,
        all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android"))
    ))]
    fn list(&self) -> Result<Vec<BinItem>, String> {
        let items = trash::os_limited::list().map_err(|err| format!("Couldn't read the Recycle Bin: {err}."))?;
        Ok(items
            .into_iter()
            .map(|item| {
                let bytes = trash::os_limited::metadata(&item)
                    .ok()
                    .and_then(|meta| meta.size.size())
                    .unwrap_or_else(|| handyman_scan::measure(&content_path(&item.id), &|| false).bytes);
                BinItem {
                    original: item.original_path(),
                    deleted_at: Timestamp::from_second(item.time_deleted).unwrap_or(Timestamp::UNIX_EPOCH),
                    bytes,
                    id: item.id,
                }
            })
            .collect())
    }

    #[cfg(any(
        windows,
        all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android"))
    ))]
    fn purge(&self, item: &BinItem) -> Result<(), String> {
        trash::os_limited::purge_all([trash_item(item)])
            .map_err(|err| format!("Couldn't delete it from the Recycle Bin: {err}."))
    }

    #[cfg(any(
        windows,
        all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android"))
    ))]
    fn restore(&self, item: &BinItem) -> Result<(), String> {
        if fs::symlink_metadata(&item.original).is_ok() {
            return Err(taken(&item.original));
        }
        match trash::os_limited::restore_all([trash_item(item)]) {
            Ok(()) => Ok(()),
            Err(trash::Error::RestoreCollision { .. }) => Err(taken(&item.original)),
            Err(err) => Err(format!("Couldn't put it back: {err}.")),
        }
    }

    #[cfg(not(any(
        windows,
        all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android"))
    )))]
    fn list(&self) -> Result<Vec<BinItem>, String> {
        Err("Handyman can't read the Recycle Bin on this system.".into())
    }

    #[cfg(not(any(
        windows,
        all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android"))
    )))]
    fn purge(&self, _item: &BinItem) -> Result<(), String> {
        Err("Handyman can't empty the Recycle Bin on this system.".into())
    }

    #[cfg(not(any(
        windows,
        all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android"))
    )))]
    fn restore(&self, _item: &BinItem) -> Result<(), String> {
        Err("Handyman can't read the Recycle Bin on this system.".into())
    }
}

/// The trash crate's form of an item.
#[cfg(any(
    windows,
    all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android"))
))]
fn trash_item(item: &BinItem) -> trash::TrashItem {
    trash::TrashItem {
        id: item.id.clone(),
        name: item.original.file_name().unwrap_or_default().to_os_string(),
        original_parent: item.original.parent().map(Path::to_path_buf).unwrap_or_default(),
        time_deleted: item.deleted_at.as_second(),
    }
}

/// Why something can't go back: its place is taken.
fn taken(original: &Path) -> String {
    format!(
        "Something new is at {} now, so it stays in the Recycle Bin.",
        original.display()
    )
}

/// Where an item's content is. On Windows the id is the file inside the Recycle Bin
/// itself. In a Linux Trash it is the `.trashinfo` file beside it.
fn content_path(id: &OsString) -> PathBuf {
    let id = Path::new(id);
    if id.extension().is_some_and(|ext| ext == "trashinfo")
        && let (Some(info), Some(stem)) = (id.parent(), id.file_stem())
        && let Some(trash) = info.parent()
    {
        return trash.join("files").join(stem);
    }
    id.to_path_buf()
}

/// Windows' reasons, from the shell's copy engine, in plain words.
fn send_error(message: &str, path: &Path) -> String {
    let says = |words: &str| message.contains(words);
    if says("too large for the Recycle Bin") {
        "Too big for the Recycle Bin, so it was left. Delete it yourself if you're sure.".into()
    } else if says("Recycle Bin is not available") || says("Recycle Bin could not be found") {
        "This drive has no Recycle Bin, so it was left.".into()
    } else if says("too deep for the Recycle Bin") {
        "Its path is too long for the Recycle Bin, so it was left.".into()
    } else if says("in use by another process") {
        match handyman_win::who_is_using(path).first() {
            Some(app) => format!("In use by {app}, so it was left."),
            None => "In use by another program, so it was left.".into(),
        }
    } else if says("access denied") {
        "Windows refused access, so it was left.".into()
    } else if says("does not exist") || !path.exists() {
        "It was already gone.".into()
    } else {
        format!("Couldn't send it to the Recycle Bin: {message}.")
    }
}

/// A stand-in Recycle Bin that keeps things in a folder. For tests.
#[derive(Debug)]
pub struct FolderBin {
    dir: PathBuf,
    items: Mutex<Vec<BinItem>>,
}

impl FolderBin {
    /// A bin that keeps what it is sent in `dir`, which must exist.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        FolderBin {
            dir: dir.into(),
            items: Mutex::new(Vec::new()),
        }
    }

    /// Puts an item straight into the bin, as if `original` had been deleted at `deleted_at`.
    pub fn add(&self, original: impl Into<PathBuf>, deleted_at: Timestamp, bytes: usize) -> BinItem {
        let mut items = self.lock();
        let id = self.dir.join(format!("item-{}", items.len()));
        std::fs::write(&id, vec![0u8; bytes]).expect("the bin folder exists");
        let item = BinItem {
            id: id.into_os_string(),
            original: original.into(),
            deleted_at,
            bytes: bytes as u64,
        };
        items.push(item.clone());
        item
    }

    /// What's in the bin now.
    pub fn items(&self) -> Vec<BinItem> {
        self.lock().clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<BinItem>> {
        self.items.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl RecycleBin for FolderBin {
    fn send(&self, path: &Path) -> Result<(), String> {
        let bytes = handyman_scan::measure(path, &|| false).bytes;
        let mut items = self.lock();
        let id = self.dir.join(format!("item-{}", items.len()));
        std::fs::rename(path, &id).map_err(|err| crate::plain_error(&err, path))?;
        items.push(BinItem {
            id: id.into_os_string(),
            original: path.to_path_buf(),
            deleted_at: Timestamp::now(),
            bytes,
        });
        Ok(())
    }

    fn list(&self) -> Result<Vec<BinItem>, String> {
        Ok(self.items())
    }

    fn purge(&self, item: &BinItem) -> Result<(), String> {
        let mut items = self.lock();
        let index = items
            .iter()
            .position(|held| held.id == item.id)
            .ok_or("It was already gone from the Recycle Bin.")?;
        items.remove(index);
        delete_forever(Path::new(&item.id), None, &|| false);
        Ok(())
    }

    fn restore(&self, item: &BinItem) -> Result<(), String> {
        let mut items = self.lock();
        let index = items
            .iter()
            .position(|held| held.id == item.id)
            .ok_or("It's no longer in the Recycle Bin.")?;
        if fs::symlink_metadata(&item.original).is_ok() {
            return Err(taken(&item.original));
        }
        if let Some(folder) = item.original.parent() {
            fs::create_dir_all(folder).map_err(|err| format!("Couldn't put it back: {err}."))?;
        }
        fs::rename(&item.id, &item.original).map_err(|err| format!("Couldn't put it back: {err}."))?;
        items.remove(index);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_bin_keeps_and_purges() {
        let dir = tempfile::tempdir().unwrap();
        let bin_dir = dir.path().join("bin");
        std::fs::create_dir(&bin_dir).unwrap();
        let bin = FolderBin::new(&bin_dir);
        let file = dir.path().join("photo.png");
        std::fs::write(&file, vec![0u8; 10]).unwrap();

        bin.send(&file).unwrap();
        assert!(!file.exists());
        let items = bin.list().unwrap();
        assert_eq!((items[0].original.clone(), items[0].bytes), (file, 10));
        bin.purge(&items[0]).unwrap();
        assert!(bin.list().unwrap().is_empty());
        assert!(bin.purge(&items[0]).is_err());
    }

    #[test]
    fn linux_trash_ids_point_beside_the_content() {
        let id = OsString::from("/home/sam/.local/share/Trash/info/photo.png.trashinfo");
        assert_eq!(
            content_path(&id),
            PathBuf::from("/home/sam/.local/share/Trash/files/photo.png")
        );
    }

    #[test]
    fn the_folder_bin_puts_things_back_unless_the_place_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let bin_dir = dir.path().join("bin");
        std::fs::create_dir(&bin_dir).unwrap();
        let bin = FolderBin::new(&bin_dir);
        let shot = dir.path().join("shot.png");
        std::fs::write(&shot, "png").unwrap();
        bin.send(&shot).unwrap();
        let item = bin.items().remove(0);

        std::fs::write(&shot, "a new one").unwrap();
        assert!(bin.restore(&item).unwrap_err().starts_with("Something new is at"));
        assert_eq!(bin.items().len(), 1);

        std::fs::remove_file(&shot).unwrap();
        bin.restore(&item).unwrap();
        assert_eq!(std::fs::read_to_string(&shot).unwrap(), "png");
        assert!(bin.items().is_empty());
    }

    #[test]
    fn windows_reasons_read_plainly() {
        let path = Path::new("/nowhere/at/all.iso");
        assert!(
            send_error(
                "windows error: x: the item is too large for the Recycle Bin (0x1)",
                path
            )
            .starts_with("Too big")
        );
        assert_eq!(send_error("something else", path), "It was already gone.");
    }

    /// Uses this PC's real Recycle Bin: sends a file, finds it there, then deletes it for good.
    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn the_real_recycle_bin_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let name = format!("handyman-test-{}.txt", std::process::id());
        let file = dir.path().join(&name);
        std::fs::write(&file, "recycle me").unwrap();
        let bin = SystemRecycleBin;
        if let Err(err) = bin.send(&file) {
            // Some build machines have no Recycle Bin or Trash for their temp drive.
            eprintln!("skipped: {err}");
            return;
        }
        assert!(!file.exists());
        let found = bin
            .list()
            .unwrap()
            .into_iter()
            .find(|item| item.original.file_name() == Some(name.as_ref()))
            .expect("the file is in the Recycle Bin");
        assert_eq!(found.bytes, 10);
        bin.purge(&found).unwrap();
        assert!(
            !bin.list().unwrap().iter().any(|item| item.id == found.id),
            "and gone for good"
        );
    }
}
