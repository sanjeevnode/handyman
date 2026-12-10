//! The portable copy. A `Portable.txt` file next to Handyman.exe makes Handyman keep all of
//! its data, the windows' browser data included, in a `Data` folder beside it instead of
//! in AppData. Nothing is installed, and the folder can be moved or deleted whole.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use tauri::{Manager, Runtime, WebviewWindowBuilder};

/// The file that makes a copy portable, next to Handyman.exe.
pub const MARKER: &str = "Portable.txt";
const DATA: &str = "Data";

/// The Data folder next to Handyman.exe, when this copy is portable.
pub fn data_folder() -> Option<&'static Path> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOLDER
        .get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            beside(exe.parent()?)
        })
        .as_deref()
}

/// The Data folder for a copy of Handyman in `folder`, if `folder` has the marker file.
fn beside(folder: &Path) -> Option<PathBuf> {
    folder.join(MARKER).is_file().then(|| folder.join(DATA))
}

/// Where Handyman keeps its database, logs and notes: the Data folder of a portable copy,
/// or the app's folder in the user's AppData.
pub fn data_dir<R: Runtime>(app: &impl Manager<R>) -> tauri::Result<PathBuf> {
    match data_folder() {
        Some(folder) => Ok(folder.to_path_buf()),
        None => app.path().app_data_dir(),
    }
}

/// A window's browser data goes in the Data folder too in a portable copy. Every window
/// must use the same folder.
pub fn in_place<'a, R: Runtime, M: Manager<R>>(
    window: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    match data_folder() {
        Some(folder) => window.data_directory(folder.join("WebView")),
        None => window,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_copy_with_the_marker_is_portable() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(beside(folder.path()), None);
        std::fs::write(folder.path().join(MARKER), "Handyman portable").unwrap();
        assert_eq!(beside(folder.path()), Some(folder.path().join("Data")));
    }
}
