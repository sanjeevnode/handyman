//! The Handyman app: the background part (tray, clock, task worker and keyboard
//! shortcuts) and the window.
//!
//! The window is created when opened and destroyed when closed, so Handyman uses very
//! little memory while it sits in the tray. Closing the window never quits: only Quit in
//! the tray menu does.

// No console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod clock;
mod commands;
mod confirm;
mod files;
mod icons;
mod logfile;
mod machine;
mod memory;
mod pause;
mod portable;
mod shortcuts;
mod ssh;
mod tasks;
mod timer;
mod tray;
mod updates;
mod watcher;
mod worker;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use std::path::Path;

use handyman_engine::{RunRequest, lock, make_ready_made_tasks, startup_tasks, task_to_run};
use handyman_module::Registry;
use handyman_store::{Store, Timestamp};
use tauri::{AppHandle, Manager, RunEvent, WebviewWindowBuilder, WindowEvent};

use crate::worker::Worker;

/// The main window's label, as set in `tauri.conf.json`.
const MAIN_WINDOW: &str = "main";

/// Passed by the "start with Windows" entry, so Handyman starts quietly in the tray.
const STARTED_BY_WINDOWS: &str = "--autostart";

/// Passed by the uninstaller with a file, before anything is deleted: Handyman writes the
/// task icons it made into the file and ends. See `windows/hooks.nsh`.
const LIST_ICONS: &str = "--list-icons";

/// Passed by the uninstaller with that file, once the uninstall is done: Handyman deletes
/// the icons listed in it and ends.
const REMOVE_ICONS: &str = "--remove-icons";

/// Whether this copy has run the "At startup" tasks, which run once a session.
static STARTUP_RAN: AtomicBool = AtomicBool::new(false);

/// The app's id before version 0.3, which named its data folder.
const OLD_IDENTIFIER: &str = "io.github.sanjeevnode.handyman";

/// The log's folder, in the data folder.
pub const LOG_FOLDER: &str = "logs";

/// The database's file and the two SQLite keeps beside it while it is open.
const DATABASE_FILES: [&str; 3] = ["handyman.db", "handyman.db-wal", "handyman.db-shm"];

/// What the commands share. The database is small and used briefly, so one lock is enough.
pub struct AppState {
    pub store: Mutex<Store>,
    /// Every module in this build. Which are on is kept in the database.
    pub modules: Registry,
    /// Runs tasks, one at a time.
    pub worker: Worker,
    /// The keyboard shortcuts that run tasks.
    pub shortcuts: shortcuts::Shortcuts,
    /// The folders watched for new files.
    pub watch: watcher::Watch,
    /// What the confirmation box is asking, if anything.
    pub confirm: confirm::Confirm,
    /// The shutdown timer.
    pub timer: timer::Timer,
    /// Pause all tasks.
    pub pause: pause::Pause,
}

/// Brings the keyboard shortcuts and watched folders in step with the tasks, after
/// anything that could change them. Must not be called while the database is locked.
pub fn tasks_changed(app: &AppHandle) {
    shortcuts::sync(app);
    watcher::sync(app);
    icons::sync(app);
    tray::refresh(app);
}

fn main() {
    // A copy Windows started as administrator for one job, such as clearing Windows Temp,
    // does that job and ends: no window, no tray, and the copy already running is left be.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = handyman_modules::admin_job(&args) {
        std::process::exit(code);
    }
    let context = tauri::generate_context!();
    // The uninstaller's two halves. Either ends here, with or without its file: it never
    // starts Handyman.
    let file_after = |flag: &str| {
        let at = args.iter().position(|arg| arg == flag)?;
        Some(args.get(at + 1).map(Path::new))
    };
    if let Some(list) = file_after(LIST_ICONS) {
        // Where Tauri keeps the data folder: the user's roaming AppData, under the app's id.
        if let (Some(list), Some(folder)) = (list, dirs::data_dir()) {
            let database = folder.join(&context.config().identifier).join(DATABASE_FILES[0]);
            icons::list_for_uninstall(&database, list);
        }
        std::process::exit(0);
    }
    if let Some(list) = file_after(REMOVE_ICONS) {
        if let Some(list) = list {
            icons::remove_listed(list);
        }
        std::process::exit(0);
    }
    let app = tauri::Builder::default()
        // Opening Handyman again (from the Start menu, say) shows the window that is
        // already running instead of starting a second copy. A task's icon runs its task
        // there, in the background, and the window stays as it is.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if let Some(task) = task_to_run(&args) {
                icons::run(app, task);
            } else if args.iter().any(|arg| arg == STARTED_BY_WINDOWS) {
                // Windows started Handyman after a task's icon already had: it stays in
                // the tray and runs the startup tasks.
                run_startup_tasks(app);
            } else {
                let _ = open_main_window(app);
            }
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![STARTED_BY_WINDOWS]),
        ))
        .setup(|app| {
            let data_folder = portable::data_dir(app)?;
            std::fs::create_dir_all(&data_folder)?;
            logfile::start(&data_folder.join(LOG_FOLDER));
            // Before any window: a copy a task's icon started would otherwise be taken
            // for that task's pinned button.
            if let Err(error) = handyman_win::set_app_id(&app.config().identifier) {
                log::warn!("Couldn't set the taskbar id: {error}");
            }
            // A portable copy has no Start menu shortcut to make Windows show its notifications.
            if portable::data_folder().is_some()
                && let Err(error) = handyman_win::name_app_id(&app.config().identifier, "Handyman")
            {
                log::warn!("Couldn't name the taskbar id for notifications: {error}");
            }
            log::info!(
                "Handyman {} started{}",
                app.package_info().version,
                if std::env::args().any(|arg| arg == STARTED_BY_WINDOWS) {
                    " with Windows"
                } else {
                    ""
                }
            );
            if portable::data_folder().is_none()
                && let Ok(roaming) = app.path().data_dir()
            {
                bring_old_data(&roaming.join(OLD_IDENTIFIER), &data_folder);
            }
            // Notes such as "Handyman turned Netskope off" stay with the rest of the data.
            handyman_mod_power::keep_notes_in(data_folder.join("notes"));
            let store = Store::open(&data_folder.join("handyman.db"))?;
            // Runs cut short when Handyman last closed or crashed.
            store.close_unfinished_runs(Timestamp::now())?;
            // Runs older than Activity keeps (90 days unless changed in Settings).
            handyman_engine::forget_old_runs(&store, Timestamp::now())?;
            let modules = handyman_modules::registry();
            // Ready-made tasks from modules this copy hasn't met before. They start off.
            make_ready_made_tasks(&store, &modules, Timestamp::now())?;
            let started_by_windows = std::env::args().any(|arg| arg == STARTED_BY_WINDOWS);
            // A task's icon started Handyman: it runs that task and stays in the tray.
            let icon_task = task_to_run(&std::env::args().collect::<Vec<_>>());

            app.manage(AppState {
                store: Mutex::new(store),
                modules,
                worker: Worker::start(app.handle().clone()),
                shortcuts: shortcuts::Shortcuts::default(),
                watch: watcher::Watch::new(),
                confirm: confirm::Confirm::default(),
                timer: timer::Timer::default(),
                pause: pause::Pause::default(),
            });
            shortcuts::sync(app.handle());
            watcher::Watch::start(app.handle());
            if started_by_windows {
                run_startup_tasks(app.handle());
            }
            if let Some(task) = icon_task {
                icons::run(app.handle(), task);
            }
            clock::start(app.handle().clone());

            tray::create(app.handle())?;

            if !started_by_windows && icon_task.is_none() {
                open_main_window(app.handle())?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::setup_state,
            commands::setup_finish,
            commands::drive_space,
            commands::step_suggestions,
            commands::pick_path,
            commands::general_get,
            commands::general_set,
            commands::own_files_get,
            commands::own_files_set,
            commands::modules_list,
            commands::set_module_on,
            commands::never_touch_list,
            commands::never_touch_add,
            commands::never_touch_remove,
            tasks::tasks_list,
            tasks::task_get,
            tasks::task_save,
            tasks::task_duplicate,
            icons::task_icons,
            icons::task_icon_set,
            tasks::task_delete,
            tasks::task_set_enabled,
            tasks::activity_undo,
            tasks::task_run,
            tasks::task_preview,
            tasks::task_waiting_preview,
            tasks::task_stop,
            tasks::runs_list,
            tasks::run_activity,
            tasks::activity_totals,
            shortcuts::shortcuts_pause,
            shortcuts::shortcuts_list,
            shortcuts::app_shortcut_set,
            shortcuts::shortcut_dont_ask_set,
            commands::app_lists_get,
            commands::app_lists_set,
            confirm::confirm_state,
            confirm::confirm_yes,
            confirm::confirm_no,
            confirm::confirm_snooze,
            confirm::confirm_stuck,
            confirm::confirm_cancel,
            actions::quick_items,
            actions::quick_run,
            actions::action_run,
            actions::power_list,
            timer::timer_get,
            timer::timer_set,
            timer::timer_cancel,
            pause::pause_get,
            pause::pause_set,
            memory::memory_overview,
            memory::memory_close,
            ssh::ssh_overview,
            ssh::ssh_github_create,
            ssh::ssh_github_use,
            ssh::ssh_copy_public_key,
            ssh::ssh_open_github,
            ssh::ssh_test,
            ssh::ssh_trust,
            ssh::ssh_server_save,
            ssh::ssh_server_remove,
            ssh::ssh_open_terminal,
            ssh::ssh_add_to_agent,
            ssh::ssh_agent_on,
            ssh::ssh_git_use_windows,
            ssh::ssh_pick_pem,
            files::recipe_export,
            files::recipe_open,
            files::recipe_import,
            files::backup_save,
            files::backup_open,
            files::backup_restore,
            files::diagnostics_save,
            updates::update_check,
            updates::update_state,
            updates::update_open,
        ])
        .build(context)
        .expect("Handyman could not start");

    app.run(|_app, event| {
        // Closing the last window asks to exit with no exit code. Keep running in the tray.
        // Quit in the tray menu exits with code 0, which is let through.
        if let RunEvent::ExitRequested { code: None, api, .. } = event {
            api.prevent_exit();
        }
    });
}

/// Copies the database from the data folder Handyman used before its id changed, the
/// first time this version starts. The old folder is left as it was.
fn bring_old_data(old: &Path, new: &Path) {
    if new.join(DATABASE_FILES[0]).exists() || !old.join(DATABASE_FILES[0]).exists() {
        return;
    }
    for name in DATABASE_FILES {
        let from = old.join(name);
        if from.exists() {
            let _ = std::fs::copy(&from, new.join(name));
        }
    }
}

/// Whether the main window is open and in front, so the user sees results there and
/// needs no notification.
pub fn window_in_front(app: &AppHandle) -> bool {
    app.get_webview_window(MAIN_WINDOW)
        .is_some_and(|window| window.is_visible().unwrap_or(false) && window.is_focused().unwrap_or(false))
}

/// Runs the "At startup" tasks, once a session: when Windows starts Handyman, or when
/// Windows' start reaches a copy a task's icon started first. A pause saved before ("for
/// an hour", "until turned back on") still holds.
fn run_startup_tasks(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if STARTUP_RAN.swap(true, Ordering::SeqCst) {
        return;
    }
    let tasks = {
        let store = lock(&state.store);
        match handyman_engine::paused(&store, Timestamp::now()) {
            Ok(None) => startup_tasks(&store),
            Ok(Some(_)) => Ok(Vec::new()),
            Err(error) => Err(error),
        }
    };
    match tasks {
        Ok(tasks) => {
            for task in tasks {
                state.worker.queue(RunRequest::new(task.task_id, task.started_by));
            }
        }
        Err(error) => log::warn!("Couldn't read the startup tasks: {error}"),
    }

    // Close everything may have turned Netskope Client off before the restart.
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(message) = handyman_mod_power::after_sign_in() {
            use tauri_plugin_notification::NotificationExt;
            let _ = app
                .notification()
                .builder()
                .title("Netskope Client is still off")
                .body(message)
                .show();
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
    let window = portable::in_place(WebviewWindowBuilder::from_config(app, &config)?).build()?;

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
