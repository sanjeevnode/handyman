//! The shutdown timer: shut down in N minutes, or at a set time. It is the app's own, not
//! a task: set it from the tray, the quick menu, Home or Win + Ctrl + Alt + T. When it
//! runs out, the confirmation box counts down 60 seconds, with Snooze and Cancel.
//!
//! It lives only while Handyman runs: a timer set before a restart is gone after it.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use handyman_engine::StartedBy;
use handyman_store::Timestamp;
use jiff::civil::Time;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, ZonedDateTime as Zoned};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::AppState;

/// Sent to every window when the timer is set, runs out or is cancelled.
const CHANGED: &str = "timer-changed";
/// The longest timer: a day.
const MOST_MINUTES: u32 = 24 * 60;

#[derive(Default)]
pub struct Timer {
    /// When it runs out, and which setting of it this is.
    at: Mutex<Option<(u64, Timestamp)>>,
    count: Mutex<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerView {
    at: Timestamp,
}

impl Timer {
    /// When the PC shuts down, if the timer is set.
    pub fn when(&self) -> Option<Timestamp> {
        self.at.lock().unwrap_or_else(PoisonError::into_inner).map(|(_, at)| at)
    }
}

/// The next time the clock shows `text`, such as "23:30": today, or tomorrow if it has passed.
fn next_time(text: &str, now: &Zoned) -> Result<Timestamp, String> {
    let wrong = || format!("\"{text}\" isn't a time. Write it like 23:30.");
    let (hour, minute) = text.trim().split_once(':').ok_or_else(wrong)?;
    let time = Time::new(
        hour.trim().parse().map_err(|_| wrong())?,
        minute.trim().parse().map_err(|_| wrong())?,
        0,
        0,
    )
    .map_err(|_| wrong())?;
    let today = now
        .date()
        .to_datetime(time)
        .to_zoned_datetime(now.time_zone().clone())
        .map_err(|error| error.to_string())?;
    let at = if today.timestamp() > now.timestamp() {
        today
    } else {
        today.tomorrow().map_err(|error| error.to_string())?
    };
    Ok(at.timestamp())
}

fn changed(app: &AppHandle) {
    let _ = app.emit(CHANGED, ());
    crate::tray::refresh(app);
}

/// When the timer runs out, if it is set.
#[tauri::command]
pub fn timer_get(state: State<'_, AppState>) -> Option<TimerView> {
    state.timer.when().map(|at| TimerView { at })
}

/// Sets the timer: in `minutes`, or at a time of day such as "23:30". Replaces one set before.
#[tauri::command]
pub fn timer_set(app: AppHandle, minutes: Option<u32>, at: Option<String>) -> Result<TimerView, String> {
    let now = Timestamp::now();
    let when = match (minutes, at.as_deref()) {
        (Some(minutes), None) if (1..=MOST_MINUTES).contains(&minutes) => {
            now + SignedDuration::from_mins(i64::from(minutes))
        }
        (Some(_), None) => return Err("Pick between 1 minute and 24 hours.".into()),
        (None, Some(text)) => next_time(
            text,
            &now.to_zoned_datetime(TimeZone::try_system().unwrap_or(TimeZone::UTC)),
        )?,
        _ => return Err("Set the timer in minutes or for a time of day.".into()),
    };
    let state = app.state::<AppState>();
    let id = {
        let mut count = state.timer.count.lock().unwrap_or_else(PoisonError::into_inner);
        *count += 1;
        *count
    };
    *state.timer.at.lock().unwrap_or_else(PoisonError::into_inner) = Some((id, when));
    let handle = app.clone();
    std::thread::spawn(move || wait(&handle, id));
    changed(&app);
    Ok(TimerView { at: when })
}

/// Cancels the timer.
#[tauri::command]
pub fn timer_cancel(app: AppHandle) {
    let state = app.state::<AppState>();
    state.timer.at.lock().unwrap_or_else(PoisonError::into_inner).take();
    changed(&app);
}

/// Waits for this setting of the timer to run out, then asks to shut down.
fn wait(app: &AppHandle, id: u64) {
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let state = app.state::<AppState>();
        let mut at = state.timer.at.lock().unwrap_or_else(PoisonError::into_inner);
        match *at {
            Some((current, when)) if current == id => {
                if Timestamp::now() < when {
                    continue;
                }
                *at = None;
            }
            // Cancelled, or set again.
            _ => return,
        }
        drop(at);
        if let Err(error) = crate::actions::run_action(app, "shutDown", StartedBy::Timer) {
            eprintln!("Handyman: the shutdown timer couldn't start: {error}");
        }
        changed(app);
        return;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Zoned {
        text.parse().unwrap()
    }

    #[test]
    fn a_time_of_day_is_today_or_tomorrow() {
        let now = at("2026-12-09T22:00:00+00:00[UTC]");
        assert_eq!(
            next_time("23:30", &now).unwrap(),
            "2026-12-09T23:30:00Z".parse().unwrap()
        );
        assert_eq!(
            next_time("7:05", &now).unwrap(),
            "2026-12-10T07:05:00Z".parse().unwrap()
        );
        assert_eq!(
            next_time("22:00", &now).unwrap(),
            "2026-12-10T22:00:00Z".parse().unwrap()
        );
        assert!(next_time("25:00", &now).is_err());
        assert!(next_time("soon", &now).is_err());
    }
}
