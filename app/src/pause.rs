//! Pause all tasks: for an hour, until Handyman next starts, or until turned back on.
//! While paused, schedules, startup and new files start nothing. What the user starts
//! (Run now, a shortcut, the quick menu) still runs.

use std::sync::atomic::{AtomicBool, Ordering};

use handyman_engine::{Paused, lock, paused, set_paused};
use handyman_store::Timestamp;
use jiff::SignedDuration;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::AppState;

/// Sent to every window when tasks are paused or turned back on.
const CHANGED: &str = "pause-changed";

#[derive(Default)]
pub struct Pause {
    /// Paused until Handyman next starts: kept only in memory, so a restart ends it.
    until_restart: AtomicBool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PauseView {
    /// "hour", "restart" or "turnedOn"; none when tasks aren't paused.
    pub how: Option<&'static str>,
    /// When an hour's pause ends.
    pub until: Option<Timestamp>,
}

pub fn view(app: &AppHandle) -> PauseView {
    let state = app.state::<AppState>();
    if state.pause.until_restart.load(Ordering::Relaxed) {
        return PauseView {
            how: Some("restart"),
            until: None,
        };
    }
    match paused(&lock(&state.store), Timestamp::now()) {
        Ok(Some(Paused::Time(until))) => PauseView {
            how: Some("hour"),
            until: Some(until),
        },
        Ok(Some(Paused::TurnedOn)) => PauseView {
            how: Some("turnedOn"),
            until: None,
        },
        _ => PauseView { how: None, until: None },
    }
}

/// Whether tasks are paused now, so the clock, startup and new files start nothing.
pub fn is_paused(app: &AppHandle) -> bool {
    view(app).how.is_some()
}

/// Whether tasks are paused, and how.
#[tauri::command]
pub fn pause_get(app: AppHandle) -> PauseView {
    view(&app)
}

/// Pauses all tasks ("hour", "restart" or "turnedOn"), or with "off" turns them back on.
#[tauri::command]
pub fn pause_set(app: AppHandle, how: String) -> Result<PauseView, String> {
    let state = app.state::<AppState>();
    let saved = match how.as_str() {
        "hour" => Some(Paused::Time(Timestamp::now() + SignedDuration::from_hours(1))),
        "turnedOn" => Some(Paused::TurnedOn),
        "restart" | "off" => None,
        other => return Err(format!("\"{other}\" isn't a way to pause.")),
    };
    state.pause.until_restart.store(how == "restart", Ordering::Relaxed);
    set_paused(&lock(&state.store), saved).map_err(|error| error.to_string())?;
    let _ = app.emit(CHANGED, ());
    crate::tray::refresh(&app);
    Ok(view(&app))
}
