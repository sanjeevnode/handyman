//! Keyboard shortcuts that run tasks. They work anywhere, even with the window closed,
//! while Handyman is in the tray.
//!
//! The shortcuts come from the tasks: each task that is on and starts "With a keyboard
//! shortcut" gets one. [`sync`] registers them again after anything that could change
//! them: saving, deleting or turning a task on or off, and turning the Keyboard shortcuts
//! module on or off.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use handyman_engine::{RunRequest, StartedBy, lock, module_is_on, shortcut_tasks};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::AppState;

/// What the shortcuts share with the rest of the app.
#[derive(Default)]
pub struct Shortcuts {
    /// Why a task's shortcut does nothing, by task, such as keys another app has taken.
    problems: Mutex<HashMap<i64, String>>,
}

impl Shortcuts {
    /// Why this task's shortcut does nothing right now, if it doesn't work.
    pub fn problem(&self, task_id: i64) -> Option<String> {
        hold(&self.problems).get(&task_id).cloned()
    }
}

/// Registers the shortcut of every task that is on, in place of the ones before.
///
/// Must not be called while the database is locked: it reads the tasks itself.
pub fn sync(app: &AppHandle) {
    let state = app.state::<AppState>();
    let global = app.global_shortcut();
    let _ = global.unregister_all();

    let (module_on, tasks) = {
        let store = lock(&state.store);
        (
            module_is_on(&store, &state.modules, "shortcuts").unwrap_or(true),
            shortcut_tasks(&store, true).unwrap_or_default(),
        )
    };
    let mut problems = HashMap::new();
    for task in tasks {
        if !module_on {
            problems.insert(
                task.task_id,
                format!(
                    "Keyboard shortcuts is turned off in Settings, so {} does nothing.",
                    task.keys
                ),
            );
            continue;
        }
        let task_id = task.task_id;
        let registered = task
            .keys
            .hotkey_text()
            .parse::<Shortcut>()
            .map_err(|error| error.to_string())
            .and_then(|shortcut| {
                global
                    .on_shortcut(shortcut, move |app, _shortcut, event| {
                        if event.state == ShortcutState::Pressed {
                            run(app, task_id);
                        }
                    })
                    .map_err(|error| error.to_string())
            });
        if registered.is_err() {
            problems.insert(
                task_id,
                format!(
                    "{} doesn't work: Windows or another app already uses it. Pick other keys.",
                    task.keys
                ),
            );
        }
    }
    *hold(&state.shortcuts.problems) = problems;
}

/// Runs a task because its shortcut was pressed. It runs in the background like any other
/// run, and its result shows as a notification: the window never opens for it.
fn run(app: &AppHandle, task_id: i64) {
    // Holding the keys down, or pressing them twice, runs it once.
    app.state::<AppState>()
        .worker
        .queue(RunRequest::new(task_id, StartedBy::Shortcut));
}

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Pauses the shortcuts while the task editor records new keys, so pressing a task's
/// current keys there doesn't run it. `false` brings them back.
#[tauri::command]
pub fn shortcuts_pause(app: AppHandle, paused: bool) {
    if paused {
        let _ = app.global_shortcut().unregister_all();
    } else {
        sync(&app);
    }
}
