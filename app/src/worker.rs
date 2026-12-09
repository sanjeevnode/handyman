//! The worker: one thread that runs tasks one at a time, so two tasks never work on the
//! same files at once. Runs come from the window (Run now), the clock and startup.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use handyman_engine::{RunRequest, RunResult, Runner, StopFlag, TaskPlan};
use handyman_store::Outcome;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::AppState;
use crate::machine::ThisPc;

/// Sent to the window when a run starts or ends, so open screens refresh.
pub const RUNS_CHANGED: &str = "runs-changed";

pub type Reply = Result<RunResult, String>;

struct Job {
    request: RunRequest,
    reply: Option<Sender<Reply>>,
}

/// The run in progress.
#[derive(Clone)]
struct Current {
    task_id: i64,
    stop: StopFlag,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RunsChanged {
    task_id: i64,
    running: bool,
}

pub struct Worker {
    jobs: Sender<Job>,
    current: Arc<Mutex<Option<Current>>>,
    /// Tasks waiting in the queue, so the clock doesn't queue one twice.
    queued: Arc<Mutex<Vec<i64>>>,
    /// The last plan shown or waiting for each task, for the Preview screen to approve.
    previews: Arc<Mutex<HashMap<i64, TaskPlan>>>,
}

impl Worker {
    pub fn start(app: AppHandle) -> Self {
        let (jobs, inbox) = channel();
        let worker = Worker {
            jobs,
            current: Arc::default(),
            queued: Arc::default(),
            previews: Arc::default(),
        };
        let shared = (worker.current.clone(), worker.queued.clone(), worker.previews.clone());
        std::thread::Builder::new()
            .name("handyman-worker".into())
            .spawn(move || work(app, inbox, shared))
            .expect("the worker thread starts");
        worker
    }

    /// Queues a run that nobody waits for (schedule, startup). Skipped if that task is
    /// already queued or running.
    pub fn queue(&self, request: RunRequest) {
        let task_id = request.task_id;
        {
            let mut queued = lock(&self.queued);
            if queued.contains(&task_id) || self.running() == Some(task_id) {
                return;
            }
            queued.push(task_id);
        }
        let _ = self.jobs.send(Job { request, reply: None });
    }

    /// Queues a run and returns where its result will arrive.
    pub fn submit(&self, request: RunRequest) -> Receiver<Reply> {
        let (reply, answer) = channel();
        lock(&self.queued).push(request.task_id);
        let _ = self.jobs.send(Job {
            request,
            reply: Some(reply),
        });
        answer
    }

    /// The plans waiting for the Preview screen, by task.
    pub fn previews(&self) -> std::sync::MutexGuard<'_, HashMap<i64, TaskPlan>> {
        lock(&self.previews)
    }

    /// The task running now, if any.
    pub fn running(&self) -> Option<i64> {
        lock(&self.current).as_ref().map(|current| current.task_id)
    }

    /// Whether a task is queued or running.
    pub fn busy_with(&self, task_id: i64) -> bool {
        self.running() == Some(task_id) || lock(&self.queued).contains(&task_id)
    }

    /// Presses Stop on a task's run. Returns false if it isn't running.
    pub fn stop(&self, task_id: i64) -> bool {
        match lock(&self.current).as_ref() {
            Some(current) if current.task_id == task_id => {
                current.stop.stop();
                true
            }
            _ => false,
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

type Shared = (
    Arc<Mutex<Option<Current>>>,
    Arc<Mutex<Vec<i64>>>,
    Arc<Mutex<HashMap<i64, TaskPlan>>>,
);

fn work(app: AppHandle, inbox: Receiver<Job>, (current, queued, previews): Shared) {
    for Job { request, reply } in inbox {
        let task_id = request.task_id;
        let started_by = request.started_by;
        let stop = StopFlag::new();
        *lock(&current) = Some(Current {
            task_id,
            stop: stop.clone(),
        });
        lock(&queued).retain(|id| *id != task_id);
        let _ = app.emit(RUNS_CHANGED, RunsChanged { task_id, running: true });

        let state = app.state::<AppState>();
        let runner = Runner {
            store: &state.store,
            registry: &state.modules,
            machine: &ThisPc,
        };
        let result = runner.run(request, &stop).map_err(|error| error.to_string());

        *lock(&current) = None;
        let _ = app.emit(
            RUNS_CHANGED,
            RunsChanged {
                task_id,
                running: false,
            },
        );

        match &result {
            Ok(RunResult::NeedsPreview { plan, .. } | RunResult::NeedsConfirm { plan }) => {
                lock(&previews).insert(task_id, plan.clone());
            }
            Ok(RunResult::Recorded { .. }) => {
                lock(&previews).remove(&task_id);
            }
            Err(_) => {}
        }
        if !started_by.by_the_user() {
            notify(&app, &result);
        }
        if let Some(reply) = reply {
            let _ = reply.send(result);
        }
    }
}

/// A short Windows notification for runs the user didn't start themselves.
fn notify(app: &AppHandle, result: &Reply) {
    let (title, body) = match result {
        Ok(RunResult::Recorded { run }) => {
            let name = run.task_name.clone().unwrap_or_else(|| "A task".into());
            match run.outcome {
                // Quiet when a run was skipped for a condition: that's the task working.
                Some(Outcome::Skipped) | None => return,
                Some(Outcome::Done) if run.freed_bytes > 0 => {
                    (name, format!("{}. Freed {}.", summary(run), size(run.freed_bytes)))
                }
                Some(Outcome::Done) => (name, summary(run)),
                Some(Outcome::Failed) => (format!("{name} didn't finish"), summary(run)),
                Some(Outcome::Stopped) => (format!("{name} stopped"), summary(run)),
            }
        }
        Ok(RunResult::NeedsPreview { plan, .. }) => (
            format!("{} is waiting for you", plan.task_name),
            format!(
                "It found {} to clean up. Open Handyman to look at the list first.",
                size(plan.total_bytes())
            ),
        ),
        Ok(RunResult::NeedsConfirm { plan }) => (
            format!("{} is waiting for you", plan.task_name),
            "Open Handyman to say yes.".into(),
        ),
        Err(message) => ("A task couldn't run".into(), message.clone()),
    };
    let _ = app.notification().builder().title(title).body(body).show();
}

fn summary(run: &handyman_store::RunRow) -> String {
    run.summary.clone().unwrap_or_default()
}

/// A size in plain units, such as "1.2 GB" or "340 MB".
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    match unit {
        0 => format!("{bytes} bytes"),
        _ if value < 10.0 => format!("{value:.1} {}", UNITS[unit]),
        _ => format!("{value:.0} {}", UNITS[unit]),
    }
}

#[cfg(test)]
mod tests {
    use super::size;

    #[test]
    fn sizes_read_plainly() {
        assert_eq!(size(512), "512 bytes");
        assert_eq!(size(1536), "1.5 KB");
        assert_eq!(size(340 * 1024 * 1024), "340 MB");
        assert_eq!(size(1_288_490_189), "1.2 GB");
    }
}
