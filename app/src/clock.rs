//! The clock: every half minute, asks the engine which scheduled tasks are due and queues
//! them. Runs missed while the PC was off or asleep are caught up on the first check.
//! While tasks are paused, what comes due is let pass.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use handyman_engine::{RunRequest, due_tasks, lock};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tauri::{AppHandle, Manager};

use crate::AppState;

const EVERY: Duration = Duration::from_secs(30);

/// Whether tasks were paused at the last tick, so the tray changes when an hour's pause ends.
static WAS_PAUSED: AtomicBool = AtomicBool::new(false);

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
            eprintln!("Handyman: checking schedules failed: {error}");
            return;
        }
    };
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
