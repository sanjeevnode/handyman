//! The Handyman app: the background part (tray, clock, task worker and keyboard
//! shortcuts) and the window.
//!
//! The window is created when opened and destroyed when closed, so Handyman uses very
//! little memory while it sits in the tray. Closing the window never quits: only Quit in
//! the tray menu does.

// No console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clock;
mod commands;
mod machine;
mod shortcuts;
mod tasks;
mod tray;
mod worker;

use std::sync::Mutex;

use handyman_engine::{RunRequest, startup_tasks};
use handyman_module::Registry;
use handyman_store::{Store, Timestamp};
use tauri::{AppHandle, Manager, RunEvent, WebviewWindowBuilder, WindowEvent};

use crate::worker::Worker;

/// The main window's label, as set in `tauri.conf.json`.
const MAIN_WINDOW: &str = "main";

/// Passed by the "start with Windows" entry, so Handyman starts quietly in the tray.
const STARTED_BY_WINDOWS: &str = "--autostart";

/// What the commands share. The database is small and used briefly, so one lock is enough.
pub struct AppState {
    pub store: Mutex<Store>,
    /// Every module in this build. Which are on is kept in the database.
    pub modules: Registry,
    /// Runs tasks, one at a time.
    pub worker: Worker,
    /// The keyboard shortcuts that run tasks.
    pub shortcuts: shortcuts::Shortcuts,
}

fn main() {
    let app = tauri::Builder::default()
        // Opening Handyman again (from the Start menu, say) shows the window that is
        // already running instead of starting a second copy.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let _ = open_main_window(app);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![STARTED_BY_WINDOWS]),
        ))
        .setup(|app| {
            let data_folder = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_folder)?;
            let store = Store::open(&data_folder.join("handyman.db"))?;
            // Runs cut short when Handyman last closed or crashed.
            store.close_unfinished_runs(Timestamp::now())?;
            let started_by_windows = std::env::args().any(|arg| arg == STARTED_BY_WINDOWS);
            let at_startup = if started_by_windows {
                startup_tasks(&store)?
            } else {
                Vec::new()
            };

            app.manage(AppState {
                store: Mutex::new(store),
                modules: handyman_modules::registry(),
                worker: Worker::start(app.handle().clone()),
                shortcuts: shortcuts::Shortcuts::default(),
            });
            shortcuts::sync(app.handle());
            let state = app.state::<AppState>();
            for task in at_startup {
                state.worker.queue(RunRequest::new(task.task_id, task.started_by));
            }
            clock::start(app.handle().clone());

            tray::create(app.handle())?;

            if !started_by_windows {
                open_main_window(app.handle())?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::modules_list,
            commands::set_module_on,
            commands::never_touch_list,
            commands::never_touch_add,
            commands::never_touch_remove,
            tasks::tasks_list,
            tasks::task_get,
            tasks::task_save,
            tasks::task_delete,
            tasks::task_set_enabled,
            tasks::task_run,
            tasks::task_preview,
            tasks::task_waiting_preview,
            tasks::task_stop,
            tasks::runs_list,
            tasks::run_activity,
            tasks::activity_totals,
            shortcuts::take_screen,
            shortcuts::shortcuts_pause,
        ])
        .build(tauri::generate_context!())
        .expect("Handyman could not start");

    app.run(|_app, event| {
        // Closing the last window asks to exit with no exit code. Keep running in the tray.
        // Quit in the tray menu exits with code 0, which is let through.
        if let RunEvent::ExitRequested { code: None, api, .. } = event {
            api.prevent_exit();
        }
    });
}

/// Shows the main window, creating it if it was closed.
pub fn open_main_window(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        window.unminimize()?;
        window.show()?;
        window.set_focus()?;
        return Ok(());
    }

    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == MAIN_WINDOW)
        .cloned()
        .expect("tauri.conf.json defines the main window");
    let window = WebviewWindowBuilder::from_config(app, &config)?.build()?;

    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        handyman_win::square_corners(hwnd.0 as isize);
    }

    // Recording keys in the task editor pauses the shortcuts. If the window closes part
    // way through, bring them back.
    let handle = app.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            shortcuts::sync(&handle);
        }
    });

    window.set_focus()?;
    Ok(())
}
