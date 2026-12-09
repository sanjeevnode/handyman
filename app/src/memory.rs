//! Free up memory: which apps use the most memory, and closing the ones the user picks.
//! Not a "RAM cleaner": Windows already gives cached memory back when an app needs it, so
//! the honest way to free memory is to close what you don't need.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use handyman_engine::{RunRequest, RunResult, StartedBy, app_lists, lock};
use handyman_mod_power::never_closed;
use handyman_tasks::Step;
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Manager};

use crate::AppState;

/// How many programs the screen lists.
const MOST: usize = 30;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryApp {
    /// What people call it, such as "Google Chrome".
    name: String,
    /// Its program file, such as "chrome.exe": what Close sends.
    exe: String,
    /// Memory it uses, all its processes together.
    bytes: u64,
    /// How many processes: a browser has many.
    processes: usize,
    /// It has a window on the taskbar.
    open: bool,
    /// It is on the never-close list.
    kept: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryView {
    total: u64,
    used: u64,
    apps: Vec<MemoryApp>,
}

/// Windows' own programs run from the Windows folder: they're not the user's to close.
fn windows_own(path: &Path) -> bool {
    let windows = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    path.to_string_lossy()
        .to_lowercase()
        .starts_with(&windows.to_string_lossy().to_lowercase())
}

fn overview(never_close: &[String]) -> MemoryView {
    let memory = handyman_win::memory();
    let open = handyman_win::open_apps();
    let me = std::env::current_exe()
        .ok()
        .and_then(|path| path.file_name().map(|name| name.to_string_lossy().to_lowercase()));
    let mut by_exe: BTreeMap<String, (u64, usize, Option<PathBuf>)> = BTreeMap::new();
    for program in handyman_win::programs() {
        let Some(path) = program.path.as_deref() else {
            continue;
        };
        if program.exe.is_empty()
            || never_closed(&program.exe)
            || windows_own(path)
            || me.as_deref() == Some(&program.exe)
        {
            continue;
        }
        let entry = by_exe.entry(program.exe.clone()).or_insert((0, 0, None));
        entry.0 += program.memory;
        entry.1 += 1;
        entry.2.get_or_insert_with(|| path.to_path_buf());
    }
    let mut apps: Vec<MemoryApp> = by_exe
        .into_iter()
        .map(|(exe, (bytes, processes, path))| {
            let window = open.iter().find(|app| app.exe == exe);
            let name = window
                .map(|app| app.name.clone())
                .or_else(|| path.as_deref().and_then(handyman_win::program_name))
                .unwrap_or_else(|| exe.trim_end_matches(".exe").to_string());
            let kept = never_close
                .iter()
                .any(|wanted| handyman_mod_power::names(wanted, &exe, &name));
            MemoryApp {
                name,
                open: window.is_some(),
                kept,
                exe,
                bytes,
                processes,
            }
        })
        .collect();
    apps.sort_by_key(|app| std::cmp::Reverse(app.bytes));
    apps.truncate(MOST);
    MemoryView {
        total: memory.map_or(0, |memory| memory.total),
        used: memory.map_or(0, |memory| memory.used),
        apps,
    }
}

/// The PC's memory and the programs using the most of it.
#[tauri::command]
pub async fn memory_overview(app: AppHandle) -> Result<MemoryView, String> {
    let lists = {
        let state = app.state::<AppState>();
        app_lists(&lock(&state.store)).map_err(|error| error.to_string())?
    };
    tauri::async_runtime::spawn_blocking(move || overview(&lists.never_close))
        .await
        .map_err(|error| error.to_string())
}

/// Closes the programs the user picked, the polite way. Picking them and pressing Close
/// is the yes. Apps that won't close ask in the confirmation box.
#[tauri::command]
pub async fn memory_close(app: AppHandle, apps: Vec<String>) -> Result<RunResult, String> {
    if apps.is_empty() {
        return Err("Pick at least one app to close.".into());
    }
    let step = Step::with_settings("closeApps", json!({ "apps": apps }));
    let request = RunRequest {
        confirmed: true,
        ..RunRequest::action(step, StartedBy::Button)
    };
    let answer = app.state::<AppState>().worker.submit(request, true);
    tauri::async_runtime::spawn_blocking(move || answer.recv())
        .await
        .map_err(|error| error.to_string())?
        .map_err(|_| "Handyman's worker stopped. Restart Handyman.".to_string())?
}
