//! The tray icon and its menu: Open, the power actions, the shutdown timer, Run task,
//! Pause all tasks and Quit. The menu is made again whenever what it shows changes
//! (tasks, the timer, a pause), so it is always current.

use handyman_engine::{StartedBy, lock};
use handyman_module::Guard;
use handyman_store::Timestamp;
use jiff::tz::TimeZone;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_notification::NotificationExt;

use crate::AppState;

const TRAY: &str = "handyman";

/// A time as the clock on this PC shows it, such as "23:30".
fn clock(at: Timestamp) -> String {
    at.to_zoned_datetime(TimeZone::try_system().unwrap_or(TimeZone::UTC))
        .strftime("%H:%M")
        .to_string()
}

fn item(app: &AppHandle, id: &str, text: &str) -> tauri::Result<MenuItem<Wry>> {
    MenuItem::with_id(app, id, text, true, None::<&str>)
}

/// A line that only says something, such as when the timer runs out.
fn note(app: &AppHandle, text: &str) -> tauri::Result<MenuItem<Wry>> {
    MenuItem::with_id(app, format!("note:{text}"), text, false, None::<&str>)
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let state = app.state::<AppState>();
    let menu = Menu::new(app)?;
    menu.append(&item(app, "open", "Open Handyman")?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let power = crate::actions::power_actions(app);
    if !power.is_empty() {
        for (kind, name) in &power {
            // The ones that end your work ask first, so they say so.
            let asks = state
                .modules
                .action(kind)
                .is_some_and(|action| action.guard == Guard::Confirm);
            let text = if asks {
                format!("{name}…")
            } else {
                (*name).to_string()
            };
            menu.append(&item(app, &format!("action:{kind}"), &text)?)?;
        }
        match state.timer.when() {
            Some(at) => {
                menu.append(&note(app, &format!("Shuts down at {}", clock(at)))?)?;
                menu.append(&item(app, "timer:cancel", "Cancel the timer")?)?;
            }
            None => menu.append(&item(app, "timer", "Shutdown timer…")?)?,
        }
        menu.append(&PredefinedMenuItem::separator(app)?)?;
    }

    let tasks = lock(&state.store).tasks().unwrap_or_default();
    let run = Submenu::with_id(app, "run", "Run task", !tasks.is_empty())?;
    for task in tasks.iter().filter(|task| task.enabled) {
        run.append(&item(app, &format!("task:{}", task.id), &task.name)?)?;
    }
    if tasks.iter().any(|task| task.enabled) && tasks.iter().any(|task| !task.enabled) {
        run.append(&PredefinedMenuItem::separator(app)?)?;
    }
    for task in tasks.iter().filter(|task| !task.enabled) {
        run.append(&item(
            app,
            &format!("task:{}", task.id),
            &format!("{} (off)", task.name),
        )?)?;
    }
    menu.append(&run)?;

    let paused = crate::pause::view(app);
    match paused.how {
        Some(how) => {
            let text = match (how, paused.until) {
                ("hour", Some(until)) => format!("Tasks are paused until {}", clock(until)),
                ("restart", _) => "Tasks are paused until Handyman restarts".into(),
                _ => "Tasks are paused".into(),
            };
            menu.append(&note(app, &text)?)?;
            menu.append(&item(app, "pause:off", "Turn tasks back on")?)?;
        }
        None => {
            let pause = Submenu::with_id(app, "pause", "Pause all tasks", true)?;
            pause.append(&item(app, "pause:hour", "For 1 hour")?)?;
            pause.append(&item(app, "pause:restart", "Until Handyman restarts")?)?;
            pause.append(&item(app, "pause:turnedOn", "Until I turn them back on")?)?;
            menu.append(&pause)?;
        }
    }

    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&item(app, "quit", "Quit Handyman")?)?;
    Ok(menu)
}

fn tooltip(app: &AppHandle) -> String {
    match app.state::<AppState>().timer.when() {
        Some(at) => format!("Handyman: shuts down at {}", clock(at)),
        None if crate::pause::is_paused(app) => "Handyman: tasks are paused".into(),
        None => "Handyman".into(),
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let mut tray = TrayIconBuilder::with_id(TRAY)
        .tooltip(tooltip(app))
        .menu(&menu(app)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "quit" => app.exit(0),
            id if id.starts_with("note:") => {}
            id => {
                if let Err(why) = crate::actions::dispatch(app, id, StartedBy::Button) {
                    let _ = app.notification().builder().title("Handyman").body(why).show();
                }
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = crate::open_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    // Tauri keeps the built icon registered under its id for the life of the app.
    tray.build(app)?;
    Ok(())
}

/// Makes the menu again, after tasks, the timer or a pause changed.
pub fn refresh(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY) else {
        return;
    };
    match menu(app) {
        Ok(menu) => {
            let _ = tray.set_menu(Some(menu));
        }
        Err(error) => eprintln!("Handyman: the tray menu couldn't be made: {error}"),
    }
    let _ = tray.set_tooltip(Some(tooltip(app)));
}
