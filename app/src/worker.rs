//! The worker: one thread that runs tasks one at a time, so two tasks never work on the
//! same files at once. Runs come from the window (Run now), the clock, startup, new files,
//! shortcuts, the tray, the quick menu and the shutdown timer.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use handyman_engine::{ACTION, RunRequest, RunResult, Runner, StartedBy, StopFlag, TaskPlan};
use handyman_safety::size_text as size;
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
    /// The user is watching it in the confirmation box: it shows progress there and asks
    /// about apps that won't close.
    watched: bool,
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
        let _ = self.jobs.send(Job {
            request,
            reply: None,
            watched: false,
        });
    }

    /// Queues a run the user said yes to in the confirmation box, which shows how it goes.
    pub fn queue_watched(&self, request: RunRequest) {
        lock(&self.queued).push(request.task_id);
        let _ = self.jobs.send(Job {
            request,
            reply: None,
            watched: true,
        });
    }

    /// Queues a run and returns where its result will arrive. With `watched`, questions
    /// about apps that won't close come up in the confirmation box.
    pub fn submit(&self, request: RunRequest, watched: bool) -> Receiver<Reply> {
        let (reply, answer) = channel();
        lock(&self.queued).push(request.task_id);
        let _ = self.jobs.send(Job {
            request,
            reply: Some(reply),
            watched,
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
    for Job {
        request,
        reply,
        watched,
    } in inbox
    {
        let task_id = request.task_id;
        let started_by = request.started_by;
        let asked = request.clone();
        let stop = StopFlag::new();
        *lock(&current) = Some(Current {
            task_id,
            stop: stop.clone(),
        });
        lock(&queued).retain(|id| *id != task_id);
        let _ = app.emit(RUNS_CHANGED, RunsChanged { task_id, running: true });

        let state = app.state::<AppState>();
        let in_the_box = crate::confirm::BoxPrompt::new(app.clone(), started_by);
        let runner = Runner {
            store: &state.store,
            registry: &state.modules,
            machine: &ThisPc,
            prompt: if watched { &in_the_box } else { &handyman_module::Unseen },
        };
        let result = {
            // Low CPU and disk priority while scanning and deleting, so the PC stays quick.
            let _background = handyman_win::background_mode();
            runner.run(request, &stop).map_err(|error| error.to_string())
        };

        *lock(&current) = None;
        let _ = app.emit(
            RUNS_CHANGED,
            RunsChanged {
                task_id,
                running: false,
            },
        );

        if watched {
            crate::confirm::finished(&app);
        }
        log_run(task_id, started_by, &result);
        match &result {
            // It ends the user's work, so the confirmation box asks first, whatever
            // started it. The box runs it again with the user's yes.
            Ok(RunResult::NeedsConfirm { plan }) => {
                crate::confirm::ask(&app, asked, plan.clone());
            }
            Ok(RunResult::NeedsPreview { plan, .. }) => {
                lock(&previews).insert(task_id, plan.clone());
            }
            Ok(RunResult::Recorded { .. }) => {
                lock(&previews).remove(&task_id);
            }
            Ok(RunResult::Quiet) | Err(_) => {}
        }
        // Every run happens here in the background, whatever started it. Its result shows
        // as a notification, unless the window is in front, where the user sees it anyway.
        // An action of its own, such as Lock, shows what it did: only a failure is told.
        let quiet_action = task_id == ACTION
            && matches!(&result, Ok(RunResult::Recorded { run }) if run.outcome != Some(Outcome::Failed));
        let asking = matches!(&result, Ok(RunResult::NeedsConfirm { .. }));
        if !asking && !quiet_action && (!started_by.by_the_user() || !crate::window_in_front(&app)) {
            notify(&app, &result, started_by);
        }
        if let Some(reply) = reply {
            let _ = reply.send(result);
        }
    }
}

/// One line in the app's log for each run, for a bug report.
fn log_run(task_id: i64, started_by: StartedBy, result: &Reply) {
    let by = started_by.as_str();
    match result {
        Ok(RunResult::Recorded { run }) => log::info!(
            "Run {} of task {task_id} \"{}\", started by {by}: {}. {}",
            run.id,
            run.task_name.as_deref().unwrap_or(""),
            run.outcome.map_or("unfinished", |outcome| outcome.as_str()),
            run.summary.as_deref().unwrap_or(""),
        ),
        Ok(RunResult::NeedsPreview { plan, .. }) => {
            log::info!(
                "Task {task_id}, started by {by}, waits for a look: {}",
                plan.warning.as_deref().unwrap_or("big change")
            )
        }
        Ok(RunResult::NeedsConfirm { .. }) => log::info!("Task {task_id}, started by {by}, waits for a yes"),
        Ok(RunResult::Quiet) => {}
        Err(error) => log::warn!("Task {task_id}, started by {by}, couldn't run: {error}"),
    }
}

/// A short Windows notification with how a run went. In quiet mode, only a run that
/// failed or is waiting for the user says anything. Windows' Do not disturb holds
/// notifications back either way.
fn notify(app: &AppHandle, result: &Reply, started_by: StartedBy) {
    let quiet = {
        let state = app.state::<AppState>();
        handyman_engine::general(&handyman_engine::lock(&state.store)).is_ok_and(|general| general.quiet)
    };
    let fine = matches!(result, Ok(RunResult::Recorded { run }) if matches!(run.outcome, Some(Outcome::Done | Outcome::Stopped)));
    if quiet && fine {
        return;
    }
    let (title, body) = match result {
        Ok(RunResult::Quiet) => return,
        Ok(RunResult::Recorded { run }) => {
            let name = run.task_name.clone().unwrap_or_else(|| "A task".into());
            match run.outcome {
                // Quiet when a run was skipped for a condition: that's the task working.
                Some(Outcome::Skipped) | None => return,
                // Quiet too when new files were sorted: that happens all day.
                Some(Outcome::Done) if started_by == StartedBy::NewFile => return,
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
            match &plan.warning {
                Some(warning) => format!("{warning} Nothing was changed. Open Handyman to check it."),
                None => format!(
                    "It found {} to clean up. Nothing was changed. Open Handyman to check it.",
                    size(plan.total_bytes())
                ),
            },
        ),
        Ok(RunResult::NeedsConfirm { plan }) => (
            format!("{} is waiting for you", plan.task_name),
            "Nothing was changed. Say yes in the confirmation box.".into(),
        ),
        Err(message) => ("A task couldn't run".into(), message.clone()),
    };
    let _ = app.notification().builder().title(title).body(body).show();
}

fn summary(run: &handyman_store::RunRow) -> String {
    run.summary.clone().unwrap_or_default()
}
