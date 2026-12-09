//! Commands the window can call. Each returns plain data and a readable error message.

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
    let store = state
        .store
        .lock()
        .map_err(|_| "The database is busy. Try again.".to_string())?;
    let data_folder = app.path().app_data_dir().map_err(|err| err.to_string())?;
    Ok(AppInfo {
        version: app.package_info().version.to_string(),
        data_folder: data_folder.display().to_string(),
        schema_version: store.schema_version().map_err(|err| err.to_string())?,
        task_count: store.task_count().map_err(|err| err.to_string())?,
    })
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
    let store = state
        .store
        .lock()
        .map_err(|_| "The database is busy. Try again.".to_string())?;
    state
        .modules
        .modules()
        .map(|module| {
            let info = module.info();
            let on = crate::modules::is_on(&store, &state.modules, info.id).map_err(|err| err.to_string())?;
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
pub fn set_module_on(state: State<'_, AppState>, id: String, on: bool) -> Result<(), String> {
    if state.modules.get(&id).is_none() {
        return Err(format!("There is no module called \"{id}\"."));
    }
    let store = state
        .store
        .lock()
        .map_err(|_| "The database is busy. Try again.".to_string())?;
    crate::modules::set_on(&store, &id, on).map_err(|err| err.to_string())
}
