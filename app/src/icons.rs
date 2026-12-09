//! Shortcut icons for tasks, on the desktop and in the Start menu, where they can be
//! pinned to the taskbar. Each starts Handyman with `--run-task` and the task's id: the
//! copy already running runs the task in the background, or a first copy starts in the
//! tray to run it. The window never opens for it.
//!
//! The icons Handyman made follow their tasks: [`sync`] renames them when a task is
//! renamed and deletes them when it is deleted. One the user deleted is forgotten.

use std::path::{Path, PathBuf};

use handyman_engine::{
    Icon, IconChange, IconTask, Place, RunRequest, START_MENU_FOLDER, StartedBy, icon_changes, icon_file_name, icons,
    lock, run_arguments, set_icons, taskbar_id,
};
use handyman_store::{Store, TaskRow};
use handyman_win::{KnownFolder, Link, known_folder, make_link};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::AppState;

/// Where a task's icons are, for its page.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IconsView {
    desktop: bool,
    start_menu: bool,
}

/// The folder a place's icons go in.
fn folder(place: Place) -> Option<PathBuf> {
    match place {
        Place::Desktop => known_folder(KnownFolder::Desktop),
        Place::StartMenu => known_folder(KnownFolder::StartMenu).map(|programs| programs.join(START_MENU_FOLDER)),
    }
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// The icons Handyman made whose files are still there. Those the user deleted are
/// forgotten.
fn present(app: &AppHandle) -> Result<Vec<Icon>, String> {
    let state = app.state::<AppState>();
    let store = lock(&state.store);
    let mut list = icons(&store).map_err(text)?;
    let before = list.len();
    list.retain(|icon| Path::new(&icon.path).exists());
    if list.len() != before {
        set_icons(&store, &list).map_err(text)?;
    }
    Ok(list)
}

/// Whether two paths name the same file. Windows doesn't tell upper and lower case
/// apart, so a task renamed from "Backup" to "backup" keeps its own file.
fn same_path(one: &Path, other: &Path) -> bool {
    one.to_string_lossy().to_lowercase() == other.to_string_lossy().to_lowercase()
}

fn is_for(icon: &Icon, task: IconTask) -> bool {
    icon.task_id == task.task_id && icon.made == task.made
}

fn view(list: &[Icon], task: IconTask) -> IconsView {
    let has = |place| list.iter().any(|icon| is_for(icon, task) && icon.place == place);
    IconsView {
        desktop: has(Place::Desktop),
        start_menu: has(Place::StartMenu),
    }
}

fn task_row(app: &AppHandle, task_id: i64) -> Result<TaskRow, String> {
    let state = app.state::<AppState>();
    let store = lock(&state.store);
    store
        .task(task_id)
        .map_err(text)?
        .ok_or_else(|| "That task was deleted.".into())
}

/// Where a task's icons are.
#[tauri::command]
pub fn task_icons(app: AppHandle, task_id: i64) -> Result<IconsView, String> {
    let task = IconTask::of(&task_row(&app, task_id)?);
    Ok(view(&present(&app)?, task))
}

/// Puts an icon for a task on the desktop or in the Start menu, or takes it away.
#[tauri::command]
pub fn task_icon_set(app: AppHandle, task_id: i64, place: Place, on: bool) -> Result<IconsView, String> {
    let row = task_row(&app, task_id)?;
    let task = IconTask::of(&row);
    let mut list = present(&app)?;
    let mine = |icon: &Icon| is_for(icon, task) && icon.place == place;
    if on && !list.iter().any(mine) {
        list.push(make(&app, task, place, &row.name, None)?);
    } else if !on {
        for icon in list.iter().filter(|icon| mine(icon)) {
            remove(icon)?;
        }
        list.retain(|icon| !mine(icon));
    }
    {
        let state = app.state::<AppState>();
        set_icons(&lock(&state.store), &list).map_err(text)?;
    }
    Ok(view(&list, task))
}

/// Makes a task's icon in a place, named after the task. A file of that name that
/// isn't Handyman's is left be: the icon gets a number instead. `reuse` is the icon's
/// own file when it is made again, which it may take the place of.
fn make(app: &AppHandle, task: IconTask, place: Place, name: &str, reuse: Option<&Path>) -> Result<Icon, String> {
    let folder = folder(place).ok_or("Windows didn't say where that folder is.")?;
    std::fs::create_dir_all(&folder).map_err(|error| format!("Couldn't make {}: {error}", folder.display()))?;
    let path = (1..)
        .map(|nth| folder.join(icon_file_name(name, nth)))
        .find(|path| !path.exists() || reuse.is_some_and(|own| same_path(own, path)))
        .expect("some number is free");
    let target = std::env::current_exe().map_err(text)?;
    let arguments = run_arguments(task);
    let description = format!("Runs \"{name}\" in Handyman");
    let task_id = task.task_id;
    let app_id = taskbar_id(&app.config().identifier, task);
    make_link(
        &path,
        &Link {
            target: &target,
            arguments: &arguments,
            description: &description,
            app_id: &app_id,
        },
    )
    .map_err(|error| format!("Couldn't make the shortcut: {error}"))?;
    log::info!("Made a shortcut for task {task_id} at {}", path.display());
    Ok(Icon {
        task_id,
        made: task.made,
        place,
        path: path.to_string_lossy().into_owned(),
        name: name.to_owned(),
    })
}

/// Deletes an icon's file. One already gone is fine. The Start menu folder goes when its
/// last icon does.
fn remove(icon: &Icon) -> Result<(), String> {
    let path = Path::new(&icon.path);
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("Couldn't delete {}: {error}", path.display())),
    }
    if icon.place == Place::StartMenu
        && let Some(parent) = path.parent()
        && parent.file_name().is_some_and(|name| name == START_MENU_FOLDER)
    {
        // Fails, as it should, while anything is left in it.
        let _ = std::fs::remove_dir(parent);
    }
    Ok(())
}

/// Brings the icons in step with the tasks: a deleted task's icons are deleted, and a
/// renamed task's are made again under its new name. Must not be called while the
/// database is locked.
pub fn sync(app: &AppHandle) {
    let Ok(mut list) = present(app) else { return };
    if list.is_empty() {
        return;
    }
    let tasks = {
        let state = app.state::<AppState>();
        let Ok(tasks) = lock(&state.store).tasks() else { return };
        tasks
    };
    let changes = icon_changes(&list, &tasks);
    if changes.is_empty() {
        return;
    }
    for change in changes {
        match change {
            IconChange::Remove(old) => match remove(&old) {
                Ok(()) => list.retain(|icon| icon != &old),
                // Kept in the list, so the next change tries again.
                Err(why) => log::warn!("{why}"),
            },
            IconChange::Rename { icon: old, name } => {
                let task = IconTask {
                    task_id: old.task_id,
                    made: old.made,
                };
                let new = match make(app, task, old.place, &name, Some(Path::new(&old.path))) {
                    Ok(new) => new,
                    Err(why) => {
                        log::warn!("Couldn't rename the shortcut at {}: {why}", old.path);
                        continue;
                    }
                };
                // Made again under the same name, the file is already the new icon.
                let replaced = same_path(Path::new(&new.path), Path::new(&old.path));
                if !replaced && let Err(why) = remove(&old) {
                    // The old file is still there. It stays in the list as a spare beside
                    // the new one, which the next change tries to delete again.
                    log::warn!("{why}");
                } else {
                    list.retain(|icon| icon != &old);
                }
                list.push(new);
            }
        }
    }
    let state = app.state::<AppState>();
    if let Err(error) = set_icons(&lock(&state.store), &list) {
        log::warn!("Couldn't save the list of shortcuts: {error}");
    }
}

/// The uninstaller's first half, before anything is deleted: writes the icons Handyman
/// made to `out`, for [`remove_listed`]. The database may be gone by the end, and until
/// then the uninstall can still be cancelled. Writes nothing when there are none.
pub fn list_for_uninstall(database: &Path, out: &Path) {
    if !database.exists() {
        return;
    }
    let Ok(store) = Store::open(database) else {
        return;
    };
    let list = icons(&store).unwrap_or_default();
    if !list.is_empty()
        && let Ok(json) = serde_json::to_string(&list)
    {
        let _ = std::fs::write(out, json);
    }
}

/// The uninstaller's second half, once Handyman is uninstalled: deletes the icons listed
/// by [`list_for_uninstall`], and the Start menu folder with the last of them. Only
/// shortcut files are deleted, whatever the list says. Copies pinned to the taskbar are
/// Windows' own, and stay.
pub fn remove_listed(list: &Path) {
    let Ok(text) = std::fs::read_to_string(list) else {
        return;
    };
    let Ok(icons) = serde_json::from_str::<Vec<Icon>>(&text) else {
        return;
    };
    for icon in icons {
        let is_link = Path::new(&icon.path)
            .extension()
            .is_some_and(|ending| ending.eq_ignore_ascii_case("lnk"));
        if is_link {
            let _ = remove(&icon);
        }
    }
}

/// Runs the task an icon was clicked for, in the background like its keyboard shortcut.
/// If the task was deleted, a notification says so.
pub fn run(app: &AppHandle, task: IconTask) {
    let state = app.state::<AppState>();
    let task_id = task.task_id;
    let exists = lock(&state.store)
        .task(task_id)
        .is_ok_and(|row| row.is_some_and(|row| task.is(&row)));
    if !exists {
        log::info!("A shortcut asked for task {task_id}, which is gone");
        let _ = app
            .notification()
            .builder()
            .title("This shortcut's task is gone")
            .body("Its task was deleted in Handyman, so you can delete the shortcut.")
            .show();
        return;
    }
    state.worker.queue(RunRequest::new(task_id, StartedBy::Icon));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icon(task_id: i64, place: Place, path: &Path) -> Icon {
        Icon {
            task_id,
            made: 100,
            place,
            path: path.to_string_lossy().into_owned(),
            name: "Clear Temp folder".into(),
        }
    }

    #[test]
    fn uninstalling_deletes_the_icons_and_their_folder() {
        let dir = tempfile::tempdir().unwrap();
        let desktop = dir.path().join("Desktop").join("Clear Temp folder.lnk");
        let folder = dir.path().join("Programs").join(START_MENU_FOLDER);
        let start_menu = folder.join("Clear Temp folder.lnk");
        let not_a_link = dir.path().join("Desktop").join("notes.txt");
        for file in [&desktop, &start_menu, &not_a_link] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"lnk").unwrap();
        }
        let database = dir.path().join("handyman.db");
        {
            let store = Store::open(&database).unwrap();
            let list = [
                icon(1, Place::Desktop, &desktop),
                icon(1, Place::StartMenu, &start_menu),
                icon(2, Place::Desktop, &not_a_link),
            ];
            set_icons(&store, &list).unwrap();
        }
        let list = dir.path().join("icons.json");

        // The first half only lists them.
        list_for_uninstall(&database, &list);
        assert!(desktop.exists() && start_menu.exists());
        assert_eq!(icons(&Store::open(&database).unwrap()).unwrap().len(), 3);

        // The second half works without the database, which may be gone by then.
        for file in ["handyman.db", "handyman.db-wal", "handyman.db-shm"] {
            let _ = std::fs::remove_file(dir.path().join(file));
        }
        remove_listed(&list);
        assert!(!desktop.exists());
        assert!(!start_menu.exists());
        assert!(!folder.exists());
        assert!(not_a_link.exists(), "only shortcut files are deleted");

        // No database, as when Handyman never started: no list, nothing to do.
        let none = dir.path().join("none.json");
        list_for_uninstall(&dir.path().join("none").join("handyman.db"), &none);
        assert!(!none.exists());
        remove_listed(&none);
    }

    #[test]
    fn paths_match_without_case() {
        assert!(same_path(
            Path::new("C:\\Desktop\\clear temp.lnk"),
            Path::new("C:\\Desktop\\Clear Temp.lnk")
        ));
        assert!(!same_path(
            Path::new("C:\\Desktop\\a.lnk"),
            Path::new("C:\\Desktop\\b.lnk")
        ));
    }
}
