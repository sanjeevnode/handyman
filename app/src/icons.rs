//! Shortcut icons for tasks, on the desktop and in the Start menu, where they can be
//! pinned to the taskbar. Each starts Handyman with `--run-task` and the task's id: the
//! copy already running runs the task in the background, or a first copy starts in the
//! tray to run it. The window never opens for it.
//!
//! The icons Handyman made follow their tasks: [`sync`] renames them when a task is
//! renamed and deletes them when it is deleted. One the user deleted is forgotten.

use std::path::{Path, PathBuf};

use handyman_engine::{
    Icon, IconChange, Place, RunRequest, START_MENU_FOLDER, StartedBy, icon_changes, icon_file_name, icons, lock,
    run_arguments, set_icons, taskbar_id,
};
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

fn view(list: &[Icon], task_id: i64) -> IconsView {
    let has = |place| list.iter().any(|icon| icon.task_id == task_id && icon.place == place);
    IconsView {
        desktop: has(Place::Desktop),
        start_menu: has(Place::StartMenu),
    }
}

/// Where a task's icons are.
#[tauri::command]
pub fn task_icons(app: AppHandle, task_id: i64) -> Result<IconsView, String> {
    Ok(view(&present(&app)?, task_id))
}

/// Puts an icon for a task on the desktop or in the Start menu, or takes it away.
#[tauri::command]
pub fn task_icon_set(app: AppHandle, task_id: i64, place: Place, on: bool) -> Result<IconsView, String> {
    let mut list = present(&app)?;
    let mine = |icon: &Icon| icon.task_id == task_id && icon.place == place;
    if on && !list.iter().any(mine) {
        let name = {
            let state = app.state::<AppState>();
            let store = lock(&state.store);
            store.task(task_id).map_err(text)?.ok_or("That task was deleted.")?.name
        };
        list.push(make(&app, task_id, place, &name)?);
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
    Ok(view(&list, task_id))
}

/// Makes a task's icon in a place, named after the task. A file of that name that
/// isn't Handyman's is left be: the icon gets a number instead.
fn make(app: &AppHandle, task_id: i64, place: Place, name: &str) -> Result<Icon, String> {
    let folder = folder(place).ok_or("Windows didn't say where that folder is.")?;
    std::fs::create_dir_all(&folder).map_err(|error| format!("Couldn't make {}: {error}", folder.display()))?;
    let path = (1..)
        .map(|nth| folder.join(icon_file_name(name, nth)))
        .find(|path| !path.exists())
        .expect("some number is free");
    let target = std::env::current_exe().map_err(text)?;
    let arguments = run_arguments(task_id);
    let description = format!("Runs \"{name}\" in Handyman");
    let app_id = taskbar_id(&app.config().identifier, task_id);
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
    let tasks: Vec<(i64, String)> = {
        let state = app.state::<AppState>();
        let Ok(tasks) = lock(&state.store).tasks() else { return };
        tasks.into_iter().map(|task| (task.id, task.name)).collect()
    };
    let changes = icon_changes(&list, &tasks);
    if changes.is_empty() {
        return;
    }
    for change in changes {
        let (old, new) = match change {
            IconChange::Remove(icon) => (icon, None),
            IconChange::Rename { icon, name } => match make(app, icon.task_id, icon.place, &name) {
                Ok(new) => (icon, Some(new)),
                Err(why) => {
                    log::warn!("Couldn't rename the shortcut at {}: {why}", icon.path);
                    continue;
                }
            },
        };
        if let Err(why) = remove(&old) {
            log::warn!("{why}");
        }
        list.retain(|icon| icon != &old);
        list.extend(new);
    }
    let state = app.state::<AppState>();
    if let Err(error) = set_icons(&lock(&state.store), &list) {
        log::warn!("Couldn't save the list of shortcuts: {error}");
    }
}

/// Runs the task an icon was clicked for, in the background like its keyboard shortcut.
/// If the task was deleted, a notification says so.
pub fn run(app: &AppHandle, task_id: i64) {
    let state = app.state::<AppState>();
    let exists = lock(&state.store).task(task_id).is_ok_and(|task| task.is_some());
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
