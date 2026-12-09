//! Commands the window can call for the app and its modules. Task commands are in
//! `tasks.rs`. Each returns plain data, or an error message to show as it is.

use std::path::PathBuf;

use handyman_engine::{
    add_never_touch, app_lists, finish_setup, lock, module_is_on, never_touch_list as saved_never_touch,
    remove_never_touch, set_app_lists, set_module_on as save_module_on, set_task_enabled, setup_done,
};
use handyman_module::AppLists;
use handyman_store::Timestamp;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::AppState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    data_folder: String,
    schema_version: i64,
    task_count: i64,
}

/// Basic facts for the Home and Settings screens.
#[tauri::command]
pub fn app_info(app: AppHandle, state: State<'_, AppState>) -> Result<AppInfo, String> {
    let store = lock(&state.store);
    let data_folder = app.path().app_data_dir().map_err(|err| err.to_string())?;
    Ok(AppInfo {
        version: app.package_info().version.to_string(),
        data_folder: data_folder.display().to_string(),
        schema_version: store.schema_version().map_err(|err| err.to_string())?,
        task_count: store.task_count().map_err(|err| err.to_string())?,
    })
}

/// Whether the first-run setup is done. Until it is, the window opens on it.
#[tauri::command]
pub fn setup_state(state: State<'_, AppState>) -> Result<bool, String> {
    setup_done(&lock(&state.store)).map_err(|err| err.to_string())
}

/// Finishes the first-run setup: turns on the ready-made tasks the user picked, and off
/// the ones they didn't.
#[tauri::command]
pub fn setup_finish(
    app: AppHandle,
    state: State<'_, AppState>,
    turn_on: Vec<i64>,
    turn_off: Option<Vec<i64>>,
) -> Result<(), String> {
    {
        let store = lock(&state.store);
        for id in turn_on {
            set_task_enabled(&store, id, true, Timestamp::now()).map_err(|err| err.to_string())?;
        }
        for id in turn_off.unwrap_or_default() {
            set_task_enabled(&store, id, false, Timestamp::now()).map_err(|err| err.to_string())?;
        }
        finish_setup(&store).map_err(|err| err.to_string())?;
    }
    crate::tasks_changed(&app);
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveSpace {
    drive: String,
    total_bytes: u64,
    free_bytes: u64,
}

/// The size and free space of the drive Windows is on, for Home. `None` if it can't be read.
#[tauri::command]
pub fn drive_space() -> Option<DriveSpace> {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let space = handyman_win::disk_space(&drive)?;
    Some(DriveSpace {
        drive,
        total_bytes: space.total,
        free_bytes: space.free,
    })
}

/// Values worth offering for one setting of an action, such as the folders on this PC
/// that hold projects.
#[tauri::command]
pub fn step_suggestions(state: State<'_, AppState>, kind: String, setting: String) -> Vec<String> {
    state.modules.suggestions(&kind, &setting)
}

/// A module as the Settings screen shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleView {
    #[serde(flatten)]
    info: handyman_module::ModuleInfo,
    on: bool,
    actions: &'static [handyman_module::ActionInfo],
}

/// Every module, with whether it is on and the actions it brings.
#[tauri::command]
pub fn modules_list(state: State<'_, AppState>) -> Result<Vec<ModuleView>, String> {
    let store = lock(&state.store);
    state
        .modules
        .modules()
        .map(|module| {
            let info = module.info();
            let on = module_is_on(&store, &state.modules, info.id).map_err(|err| err.to_string())?;
            Ok(ModuleView {
                info,
                on,
                actions: module.actions(),
            })
        })
        .collect()
}

/// Turns a module on or off.
#[tauri::command]
pub fn set_module_on(app: AppHandle, state: State<'_, AppState>, id: String, on: bool) -> Result<(), String> {
    if state.modules.get(&id).is_none() {
        return Err(format!("There is no module called \"{id}\"."));
    }
    save_module_on(&lock(&state.store), &id, on).map_err(|err| err.to_string())?;
    // Tasks of a module turned off stop watching their folders and their shortcuts.
    crate::tasks_changed(&app);
    Ok(())
}

/// The user's never-touch list.
#[tauri::command]
pub fn never_touch_list(state: State<'_, AppState>) -> Result<Vec<PathBuf>, String> {
    saved_never_touch(&lock(&state.store)).map_err(|err| err.to_string())
}

/// Adds a folder or file to the never-touch list. Returns the list.
#[tauri::command]
pub fn never_touch_add(state: State<'_, AppState>, path: PathBuf) -> Result<Vec<PathBuf>, String> {
    add_never_touch(&lock(&state.store), &path).map_err(|err| err.to_string())
}

/// Takes a folder or file off the never-touch list. Returns the list.
#[tauri::command]
pub fn never_touch_remove(state: State<'_, AppState>, path: PathBuf) -> Result<Vec<PathBuf>, String> {
    remove_never_touch(&lock(&state.store), &path).map_err(|err| err.to_string())
}

/// The never-close and also-close lists for Close everything.
#[tauri::command]
pub fn app_lists_get(state: State<'_, AppState>) -> Result<AppLists, String> {
    app_lists(&lock(&state.store)).map_err(|err| err.to_string())
}

/// Saves the app lists, tidied. Returns them as saved.
#[tauri::command]
pub fn app_lists_set(state: State<'_, AppState>, lists: AppLists) -> Result<AppLists, String> {
    set_app_lists(&lock(&state.store), &lists).map_err(|err| err.to_string())
}
