//! Keyboard shortcuts that run tasks. They work anywhere, even with the window closed,
//! while Handyman is in the tray.
//!
//! The shortcuts come from the tasks: each task that is on and starts "With a keyboard
//! shortcut" gets one. [`sync`] registers them again after anything that could change
//! them: saving, deleting or turning a task on or off, and turning the Keyboard shortcuts
//! module on or off.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use handyman_engine::{RunRequest, RunResult, StartedBy, lock, module_is_on, shortcut_tasks};
use handyman_store::Outcome;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_plugin_notification::NotificationExt;

use crate::{AppState, open_main_window};

/// Sent to the window to show a screen, such as a task's preview after its shortcut.
pub const OPEN_SCREEN: &str = "open-screen";

/// A screen for the window to show, in the same shape as the window's own routes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    pub page: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<i64>,
}

/// What the shortcuts share with the rest of the app.
#[derive(Default)]
pub struct Shortcuts {
    /// Why a task's shortcut does nothing, by task, such as keys another app has taken.
    problems: Mutex<HashMap<i64, String>>,
    /// A screen to show when the window opens. See [`take_screen`].
    screen: Mutex<Option<Screen>>,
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

/// Runs a task because its shortcut was pressed. A task that needs a look first opens its
/// preview; anything else ends with a notification, since the window may be closed.
fn run(app: &AppHandle, task_id: i64) {
    let state = app.state::<AppState>();
    // Holding the keys down, or pressing them twice, runs it once.
    if state.worker.busy_with(task_id) {
        return;
    }
    let answer = state.worker.submit(RunRequest::new(task_id, StartedBy::Shortcut));
    let app = app.clone();
    std::thread::spawn(move || {
        let Ok(result) = answer.recv() else {
            return;
        };
        match result {
            Ok(RunResult::NeedsPreview { .. }) => show(
                &app,
                Screen {
                    page: "preview",
                    task_id: Some(task_id),
                },
            ),
            Ok(RunResult::NeedsConfirm { plan }) => {
                notify(
                    &app,
                    &format!("{} needs a yes", plan.task_name),
                    "Press Run now on it in Tasks to go ahead.",
                );
                show(
                    &app,
                    Screen {
                        page: "tasks",
                        task_id: None,
                    },
                );
            }
            Ok(RunResult::Recorded { run }) => {
                let name = run.task_name.clone().unwrap_or_else(|| "A task".into());
                let summary = run.summary.clone().unwrap_or_default();
                let title = match run.outcome {
                    Some(Outcome::Failed) => format!("{name} didn't finish"),
                    Some(Outcome::Stopped) => format!("{name} stopped"),
                    _ => name,
                };
                notify(&app, &title, &summary);
            }
            Err(error) => notify(&app, "The shortcut's task didn't run", &error),
        }
    });
}

/// Opens the window on a screen. A window that is already open is told straight away; a
/// new one asks for it with [`take_screen`] when it has loaded.
fn show(app: &AppHandle, screen: Screen) {
    let state = app.state::<AppState>();
    *hold(&state.shortcuts.screen) = Some(screen.clone());
    let _ = open_main_window(app);
    let _ = app.emit(OPEN_SCREEN, screen);
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    let _ = app.notification().builder().title(title).body(body).show();
}

/// The screen a shortcut asked the window to show, once. The window asks when it opens
/// and when it hears [`OPEN_SCREEN`].
#[tauri::command]
pub fn take_screen(state: tauri::State<'_, AppState>) -> Option<Screen> {
    hold(&state.shortcuts.screen).take()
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
