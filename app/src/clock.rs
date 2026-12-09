//! The clock: every half minute, asks the engine which scheduled tasks are due and queues
//! them. Runs missed while the PC was off or asleep are caught up on the first check.
//! While tasks are paused, what comes due is let pass.

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::Duration;

use handyman_engine::{RunRequest, due_tasks, lock};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tauri::{AppHandle, Manager};

use crate::AppState;

const EVERY: Duration = Duration::from_secs(30);

/// Whether tasks were paused at the last tick, so the tray changes when an hour's pause ends.
static WAS_PAUSED: AtomicBool = AtomicBool::new(false);

/// The day old runs were last forgotten, so it happens once a day while Handyman stays open.
static FORGOT_ON: AtomicI64 = AtomicI64::new(0);

pub fn start(app: AppHandle) {
    std::thread::Builder::new()
        .name("handyman-clock".into())
        .spawn(move || {
            loop {
                tick(&app);
                std::thread::sleep(EVERY);
            }
        })
        .expect("the clock thread starts");
}

fn tick(app: &AppHandle) {
    let state = app.state::<AppState>();
    // Read each time, so a change of time zone is picked up.
    let zone = TimeZone::try_system().unwrap_or(TimeZone::UTC);
    let now = Timestamp::now().to_zoned_datetime(zone);
    let due = match due_tasks(&lock(&state.store), &now) {
        Ok(due) => due,
        Err(error) => {
            log::warn!("checking schedules failed: {error}");
            return;
        }
    };
    let today = now.timestamp().as_second() / 86_400;
    if FORGOT_ON.swap(today, Ordering::Relaxed) != today
        && let Err(error) = handyman_engine::forget_old_runs(&lock(&state.store), now.timestamp())
    {
        log::warn!("forgetting old runs failed: {error}");
    }
    crate::updates::tick(app);
    let paused = crate::pause::is_paused(app);
    if WAS_PAUSED.swap(paused, Ordering::Relaxed) != paused {
        crate::tray::refresh(app);
    }
    if paused {
        return;
    }
    for task in due {
        state.worker.queue(RunRequest::new(task.task_id, task.started_by));
    }
}
