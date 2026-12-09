//! Keyboard shortcuts. They work anywhere, even with the window closed, while Handyman is
//! in the tray.
//!
//! Each task that is on and starts "With a keyboard shortcut" gets one; the ready-made
//! Shut down, Restart and Close everything tasks carry Win + Ctrl + Alt + S, R and Q. The
//! app has three of its own: the quick menu, the shutdown timer and Clean up now, whose
//! keys the user can change or turn off in Settings. [`sync`] registers them all again
//! after anything that could change them.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use handyman_engine::{
    RunRequest, StartedBy, app_shortcuts, lock, module_is_on, needs_yes, set_app_shortcut, set_shortcut_dont_ask,
    shortcut_tasks,
};
use handyman_mod_shortcuts::{Target, app_shortcuts as usual_app_shortcuts};
use handyman_store::Timestamp;
use handyman_tasks::Keys;
use handyman_tasks::Recipe;
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_plugin_notification::NotificationExt;

use crate::AppState;

/// What the shortcuts share with the rest of the app.
#[derive(Default)]
pub struct Shortcuts {
    /// Why a task's shortcut does nothing, by task, such as keys another app has taken.
    problems: Mutex<HashMap<i64, String>>,
    /// The same for the app's own shortcuts, by id.
    app_problems: Mutex<HashMap<&'static str, String>>,
}

/// The app's own shortcuts: the quick action each starts, and its name in Settings.
fn app_shortcut(target: Target) -> Option<(&'static str, &'static str)> {
    match target {
        Target::QuickMenu => Some(("quick", "Quick menu")),
        Target::Timer => Some(("timer", "Shutdown timer")),
        Target::CleanUpNow => Some(("cleanUp", "Clean up now")),
        Target::Task(_) => None,
    }
}

/// The app's own shortcuts with the keys they use now: (id, name, keys, usual keys).
/// Keys are `None` for one the user turned off.
fn app_shortcut_keys(app: &AppHandle) -> Vec<(&'static str, &'static str, Option<Keys>, Keys)> {
    let state = app.state::<AppState>();
    let changed = app_shortcuts(&lock(&state.store)).unwrap_or_default();
    usual_app_shortcuts()
        .filter_map(|(usual, target)| {
            let (id, name) = app_shortcut(target)?;
            let usual = Keys::parse(usual).ok()?;
            let keys = match changed.get(id) {
                Some(Some(keys)) => Keys::parse(keys).ok(),
                Some(None) => None,
                None => Some(usual.clone()),
            };
            Some((id, name, keys, usual))
        })
        .collect()
}

/// The keys of the app's own shortcuts by quick action id, for the quick menu.
pub fn app_keys(app: &AppHandle) -> Vec<(&'static str, String)> {
    app_shortcut_keys(app)
        .into_iter()
        .filter_map(|(id, _, keys, _)| keys.map(|keys| (id, keys.to_string())))
        .collect()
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
        let (task_id, dont_ask) = (task.task_id, task.dont_ask);
        let registered = task
            .keys
            .hotkey_text()
            .parse::<Shortcut>()
            .map_err(|error| error.to_string())
            .and_then(|shortcut| {
                global
                    .on_shortcut(shortcut, move |app, _shortcut, event| {
                        if event.state == ShortcutState::Pressed {
                            run(app, task_id, dont_ask);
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

    let mut app_problems = HashMap::new();
    let power_on = module_is_on(&lock(&state.store), &state.modules, "power").unwrap_or(false);
    for (id, name, keys, _) in app_shortcut_keys(app) {
        let Some(keys) = keys else { continue };
        if !module_on || (id == "timer" && !power_on) {
            continue;
        }
        let registered = keys
            .hotkey_text()
            .parse::<Shortcut>()
            .map_err(|error| error.to_string())
            .and_then(|shortcut| {
                global
                    .on_shortcut(shortcut, move |app, _shortcut, event| {
                        if event.state == ShortcutState::Pressed {
                            start(app, id, name);
                        }
                    })
                    .map_err(|error| error.to_string())
            });
        if registered.is_err() {
            app_problems.insert(
                id,
                format!("{keys} doesn't work: Windows, another app or a task already uses it. Pick other keys."),
            );
        }
    }
    *hold(&state.shortcuts.app_problems) = app_problems;
}

/// One of the app's own shortcuts was pressed. If it can't do anything, such as Clean up
/// now with no cleaning task on, a notification says why.
fn start(app: &AppHandle, id: &str, name: &str) {
    if let Err(why) = crate::actions::dispatch(app, id, StartedBy::Shortcut) {
        let _ = app.notification().builder().title(name).body(why).show();
    }
}

/// A shortcut as Settings lists it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutView {
    /// The app's own shortcut id, such as "quick", or "task:12".
    id: String,
    name: String,
    /// The keys now; none when turned off.
    keys: Option<String>,
    /// The usual keys, for the app's own shortcuts.
    usual: Option<String>,
    /// The task, for a task's shortcut: it is changed on the task.
    task_id: Option<i64>,
    /// The task is on, so its shortcut works.
    on: bool,
    /// For a task that asks before it runs (shut down, close everything): whether its keys
    /// run it without asking. None for every other shortcut.
    dont_ask: Option<bool>,
    problem: Option<String>,
}

/// Every shortcut: the app's own, then each task's.
#[tauri::command]
pub fn shortcuts_list(app: AppHandle) -> Vec<ShortcutView> {
    let state = app.state::<AppState>();
    let app_problems = hold(&state.shortcuts.app_problems).clone();
    let mut list: Vec<ShortcutView> = app_shortcut_keys(&app)
        .into_iter()
        .map(|(id, name, keys, usual)| ShortcutView {
            id: id.into(),
            name: name.into(),
            on: keys.is_some(),
            keys: keys.map(|keys| keys.to_string()),
            usual: Some(usual.to_string()),
            task_id: None,
            dont_ask: None,
            problem: app_problems.get(id).cloned(),
        })
        .collect();
    let tasks = shortcut_tasks(&lock(&state.store), false).unwrap_or_default();
    let asks: Vec<i64> = {
        let store = lock(&state.store);
        tasks
            .iter()
            .filter(|task| {
                store
                    .task(task.task_id)
                    .ok()
                    .flatten()
                    .and_then(|row| Recipe::from_json(&row.recipe).ok())
                    .is_some_and(|recipe| needs_yes(&state.modules, &recipe))
            })
            .map(|task| task.task_id)
            .collect()
    };
    let enabled: Vec<i64> = shortcut_tasks(&lock(&state.store), true)
        .unwrap_or_default()
        .iter()
        .map(|task| task.task_id)
        .collect();
    list.extend(tasks.into_iter().map(|task| ShortcutView {
        id: format!("task:{}", task.task_id),
        name: task.name,
        keys: Some(task.keys.to_string()),
        usual: None,
        task_id: Some(task.task_id),
        on: enabled.contains(&task.task_id),
        dont_ask: asks.contains(&task.task_id).then_some(task.dont_ask),
        problem: state.shortcuts.problem(task.task_id),
    }));
    list
}

/// Changes the keys of one of the app's own shortcuts, or with none turns it off.
#[tauri::command]
pub fn app_shortcut_set(app: AppHandle, id: String, keys: Option<String>) -> Result<(), String> {
    let known = usual_app_shortcuts().any(|(_, target)| app_shortcut(target).is_some_and(|(known, _)| known == id));
    if !known {
        return Err(format!("\"{id}\" isn't one of Handyman's shortcuts."));
    }
    {
        let state = app.state::<AppState>();
        set_app_shortcut(&lock(&state.store), &id, keys.as_deref()).map_err(|error| error.to_string())?;
    }
    sync(&app);
    Ok(())
}

/// Runs a task because its shortcut was pressed. It runs in the background like any other
/// run, and its result shows as a notification: the window never opens for it. With
/// `dont_ask`, a task that shuts down or closes apps goes ahead without the confirmation
/// box, as the user chose in Settings.
fn run(app: &AppHandle, task_id: i64, dont_ask: bool) {
    if dont_ask && let Err(error) = crate::confirm::settle_ticks(app, task_id) {
        log::warn!("Couldn't settle the ticks for task {task_id}: {error}");
    }
    // Whether it asks is decided when the run starts, from the task as it is then.
    let request = RunRequest {
        dont_ask,
        ..RunRequest::new(task_id, StartedBy::Shortcut)
    };
    // Holding the keys down, or pressing them twice, runs it once.
    app.state::<AppState>().worker.queue(request);
}

/// Lets a task's shortcut run it without the confirmation box, or makes it ask again.
#[tauri::command]
pub fn shortcut_dont_ask_set(app: AppHandle, task_id: i64, dont_ask: bool) -> Result<(), String> {
    {
        let state = app.state::<AppState>();
        set_shortcut_dont_ask(&lock(&state.store), &state.modules, task_id, dont_ask, Timestamp::now())
            .map_err(|error| error.to_string())?;
    }
    crate::tasks_changed(&app);
    Ok(())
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
