//! Quick actions: the power buttons on Home, the quick menu, the tray menu and the app's
//! own shortcuts all start things here, by id:
//!
//! - `action:<kind>`: one action on its own, such as `action:sleep`
//! - `task:<id>`: a task, run now in the background
//! - `timer`: the shutdown timer box; `timer:cancel` cancels the timer
//! - `cleanUp`: every task that is on and only cleans
//! - `pause:hour`, `pause:restart`, `pause:turnedOn`, `pause:off`
//! - `open`: Handyman's window

use handyman_engine::{RunRequest, StartedBy, last_settings, lock, module_is_on, tasks_only_using};
use handyman_tasks::Step;
use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::AppState;

/// The quick menu's window label.
pub const QUICK_WINDOW: &str = "quick";

/// The power actions, in the order the menus show them.
const POWER: &[&str] = &[
    "shutDown",
    "restart",
    "signOut",
    "sleep",
    "hibernate",
    "lock",
    "closeEverything",
];

/// The modules whose tasks only clean, for Clean up now.
const CLEANING: &[&str] = &["cleaning", "dev-cleaning"];

/// The power actions that can be offered now: the module is on, and hibernate only where
/// Windows has it turned on.
pub fn power_actions(app: &AppHandle) -> Vec<(&'static str, &'static str)> {
    let state = app.state::<AppState>();
    let on = module_is_on(&lock(&state.store), &state.modules, "power").unwrap_or(false);
    if !on {
        return Vec::new();
    }
    let hibernate = handyman_win::can_hibernate();
    POWER
        .iter()
        .filter(|kind| **kind != "hibernate" || hibernate)
        .filter_map(|kind| state.modules.action(kind).map(|action| (action.kind, action.name)))
        .collect()
}

/// Runs one action on its own, in the background, with the settings it last ran with
/// (such as the two ticks for Shut down). Anything that ends the user's work asks first.
pub fn run_action(app: &AppHandle, kind: &str, started_by: StartedBy) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.modules.action(kind).is_none() {
        return Err(format!("There's no action called \"{kind}\"."));
    }
    let mut step = Step::new(kind);
    step.params = last_settings(&lock(&state.store), kind).map_err(|error| error.to_string())?;
    state.worker.queue(RunRequest::action(step, started_by));
    Ok(())
}

/// Runs every task that is on and only cleans, now.
pub fn clean_up_now(app: &AppHandle) -> Result<usize, String> {
    let state = app.state::<AppState>();
    let tasks = tasks_only_using(&lock(&state.store), &state.modules, CLEANING).map_err(|error| error.to_string())?;
    for &task_id in &tasks {
        state.worker.queue(RunRequest::new(task_id, StartedBy::Shortcut));
    }
    Ok(tasks.len())
}

/// Starts what a quick action id names. See the top of this file.
pub fn dispatch(app: &AppHandle, id: &str, started_by: StartedBy) -> Result<(), String> {
    match id.split_once(':') {
        Some(("action", kind)) => run_action(app, kind, started_by),
        Some(("task", task)) => {
            let task_id: i64 = task.parse().map_err(|_| format!("\"{task}\" isn't a task."))?;
            app.state::<AppState>()
                .worker
                .queue(RunRequest::new(task_id, StartedBy::Button));
            Ok(())
        }
        Some(("pause", how)) => crate::pause::pause_set(app.clone(), how.to_string()).map(|_| ()),
        Some(("timer", "cancel")) => {
            crate::timer::timer_cancel(app.clone());
            Ok(())
        }
        None if id == "timer" => {
            open_quick(app, "timer");
            Ok(())
        }
        None if id == "cleanUp" => match clean_up_now(app)? {
            0 => Err("No cleaning task is on. Turn one on in Tasks.".into()),
            _ => Ok(()),
        },
        None if id == "open" => crate::open_main_window(app).map_err(|error| error.to_string()),
        None if id == "quick" => {
            open_quick(app, "menu");
            Ok(())
        }
        _ => Err(format!("\"{id}\" isn't something Handyman can do.")),
    }
}

/// Opens the quick menu, or the timer box in the same small window.
pub fn open_quick(app: &AppHandle, mode: &str) {
    use tauri::Emitter;
    if let Some(window) = app.get_webview_window(QUICK_WINDOW) {
        let _ = window.emit("quick-mode", mode);
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let built = crate::portable::in_place(WebviewWindowBuilder::new(
        app,
        QUICK_WINDOW,
        WebviewUrl::App(format!("index.html#quick={mode}").into()),
    ))
    .title("Handyman")
    .inner_size(560.0, 420.0)
    .resizable(false)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .center()
    .focused(true)
    .background_color(tauri::window::Color(0x1D, 0x1D, 0x1F, 0xFF))
    .build();
    match built {
        #[cfg(windows)]
        Ok(window) => {
            if let Ok(hwnd) = window.hwnd() {
                handyman_win::square_corners(hwnd.0 as isize);
            }
        }
        #[cfg(not(windows))]
        Ok(_) => {}
        Err(error) => log::warn!("the quick menu couldn't open: {error}"),
    }
}

/// One line of the quick menu.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickItem {
    id: String,
    label: String,
    /// "Power and apps", "Tasks" or "Handyman", to group by.
    group: &'static str,
    /// Its shortcut, such as "Win+Ctrl+Alt+S".
    keys: Option<String>,
    /// More words to match when typing, such as the task's steps.
    detail: Option<String>,
}

/// Everything the quick menu offers: the power actions, every task and Handyman's own.
#[tauri::command]
pub fn quick_items(app: AppHandle) -> Vec<QuickItem> {
    let state = app.state::<AppState>();
    let mut items: Vec<QuickItem> = power_actions(&app)
        .into_iter()
        .map(|(kind, name)| QuickItem {
            id: format!("action:{kind}"),
            label: name.to_string(),
            group: "Power and apps",
            keys: None,
            detail: None,
        })
        .collect();
    if !items.is_empty() {
        items.push(QuickItem {
            id: "timer".into(),
            label: "Shutdown timer".into(),
            group: "Power and apps",
            keys: None,
            detail: Some("shut down later in minutes at a time".into()),
        });
    }
    let tasks = lock(&state.store).tasks().unwrap_or_default();
    let shortcuts = handyman_engine::shortcut_tasks(&lock(&state.store), false).unwrap_or_default();
    for task in tasks {
        let keys = shortcuts
            .iter()
            .find(|shortcut| shortcut.task_id == task.id)
            .map(|shortcut| shortcut.keys.to_string());
        // A ready-made task that is one power action, such as Shut down with its shortcut,
        // is that action's line: its keys go there, and it isn't listed twice.
        let same_action = handyman_tasks::Recipe::from_json(&task.recipe)
            .ok()
            .filter(|recipe| recipe.builtin.is_some() && recipe.steps.len() == 1 && recipe.conditions.is_empty())
            .and_then(|recipe| {
                let id = format!("action:{}", recipe.steps[0].kind);
                items.iter().position(|item| item.id == id)
            });
        if let Some(index) = same_action {
            if task.enabled && items[index].keys.is_none() {
                items[index].keys = keys;
            }
            continue;
        }
        items.push(QuickItem {
            id: format!("task:{}", task.id),
            label: task.name,
            group: "Tasks",
            keys,
            detail: (!task.enabled).then(|| "off".into()),
        });
    }
    let paused = crate::pause::is_paused(&app);
    let mine = [
        ("cleanUp", "Clean up now", "run every cleaning task"),
        if paused {
            ("pause:off", "Turn tasks back on", "resume unpause")
        } else {
            ("pause:hour", "Pause all tasks for an hour", "stop wait")
        },
        ("open", "Open Handyman", "window settings"),
    ];
    items.extend(mine.into_iter().map(|(id, label, detail)| QuickItem {
        id: id.into(),
        label: label.into(),
        group: "Handyman",
        keys: None,
        detail: Some(detail.into()),
    }));
    let keys = crate::shortcuts::app_keys(&app);
    for item in &mut items {
        if let Some((_, keys)) = keys.iter().find(|(id, _)| *id == item.id) {
            item.keys = Some(keys.clone());
        }
    }
    items
}

/// Runs a quick menu line.
#[tauri::command]
pub fn quick_run(app: AppHandle, id: String) -> Result<(), String> {
    dispatch(&app, &id, StartedBy::Shortcut)
}

/// A power button on Home.
#[tauri::command]
pub fn action_run(app: AppHandle, kind: String) -> Result<(), String> {
    run_action(&app, &kind, StartedBy::Button)
}

/// The power actions Home and the menus show now, as kind and name.
#[tauri::command]
pub fn power_list(app: AppHandle) -> Vec<(&'static str, &'static str)> {
    power_actions(&app)
}
