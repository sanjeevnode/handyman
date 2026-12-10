//! The confirmation box: a small window on top of everything that asks before a run ends
//! the user's work, without opening Handyman's main window.
//!
//! - Started by the user (a button, the tray, a shortcut, the quick menu): "Shut down?"
//!   with Yes and No, and for shut down, restart and sign out the two ticks. After Yes,
//!   the box shows progress, asks about apps that won't close, and counts down 10 seconds
//!   before the PC goes off.
//! - Started by a schedule, startup or the timer: a 60-second countdown with Shut down
//!   now, Snooze (15 minutes) and Cancel. If the keyboard or mouse was used in the last
//!   2 minutes, it waits for an answer instead, and only counts down once the PC is idle.

use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use handyman_engine::{ACTION, Machine, RunRequest, StartedBy, TaskPlan, lock, save_task, set_last_settings};
use handyman_module::{Change, Prompt, Stuck};
use handyman_store::Timestamp;
use handyman_tasks::Recipe;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::AppState;
use crate::machine::ThisPc;

/// The box's window label.
pub const WINDOW: &str = "confirm";
/// Sent to the box when what it shows changes.
const CHANGED: &str = "confirm-changed";

/// How long a run nobody started just now counts down.
const COUNTDOWN: Duration = Duration::from_secs(60);
/// The last moment to cancel after a yes, before the PC goes off.
const LAST_CHANCE: Duration = Duration::from_secs(10);
/// Snooze puts it off by this much.
const SNOOZE: Duration = Duration::from_secs(15 * 60);
/// Someone used the PC within this long, so a countdown waits for an answer first.
const RECENTLY_USED_MINUTES: u32 = 2;
/// An unanswered question about apps that won't close leaves them open after this long.
const STUCK_WAIT: Duration = Duration::from_secs(120);

/// Steps that end the session, with the two ticks.
const ENDS_SESSION: &[&str] = &["shutDown", "restart", "signOut"];

/// "Clean up files first" and "Close everything first".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ticks {
    pub clean_up_first: bool,
    pub close_everything_first: bool,
}

/// Where the box is.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "stage")]
pub enum Stage {
    /// Yes or No.
    Ask,
    /// Counting down to `ends_at`. Until the PC is idle, `ends_at` is empty: it waits.
    Countdown { ends_at: Option<Timestamp> },
    /// Running, with what it is doing now.
    Working { progress: String },
    /// Apps that didn't close, by name: Wait, Force close or Cancel.
    Stuck { apps: Vec<String> },
    /// The last seconds before the PC goes off.
    LastChance { what: String, ends_at: Timestamp },
}

/// What the box shows.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Asking {
    id: u64,
    /// "Shut down?", or the task's name for a task of several steps.
    title: String,
    task_name: String,
    /// The main action, such as "shutDown", for the box's wording.
    kind: String,
    started_by: &'static str,
    /// The two ticks, for shut down, restart and sign out.
    ticks: Option<Ticks>,
    /// What it will do, in order, such as "Close 4 apps" or "Clear Temp folder".
    steps: Vec<String>,
    /// The names of the apps and programs it will close.
    closing: Vec<String>,
    #[serde(flatten)]
    stage: Stage,
    #[serde(skip)]
    request: Option<RunRequest>,
    /// The task the box is watching run, once the user said yes.
    #[serde(skip)]
    running: Option<i64>,
}

/// An answer from the box to a run waiting on it.
enum Reply {
    Stuck(Stuck),
    Cancel,
}

#[derive(Default)]
pub struct Confirm {
    asking: Mutex<Option<Asking>>,
    /// Where the box's answer goes while a run waits for it.
    waiting: Mutex<Option<Sender<Reply>>>,
    next_id: Mutex<u64>,
}

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Confirm {
    fn next(&self) -> u64 {
        let mut id = hold(&self.next_id);
        *id += 1;
        *id
    }
}

fn changed(app: &AppHandle) {
    let _ = app.emit_to(WINDOW, CHANGED, ());
}

/// Opens the box, or brings it to the front.
fn open_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let built = crate::portable::in_place(WebviewWindowBuilder::new(
        app,
        WINDOW,
        WebviewUrl::App("index.html#confirm".into()),
    ))
    .title("Handyman")
    .inner_size(440.0, 400.0)
    .resizable(false)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(false)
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
        Err(error) => log::warn!("the confirmation box couldn't open: {error}"),
    }
}

fn close_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.close();
    }
}

/// Words for what a plan will do, step by step, and the apps it will close. With
/// `ticked`, the lead-ins are left out of the steps: the box's two ticks stand for them.
fn describe(plan: &TaskPlan, ticked: bool) -> (Vec<String>, Vec<String>) {
    let mut steps = Vec::new();
    let mut closing = Vec::new();
    for step in &plan.steps {
        let items = &step.plan.items;
        let closes: Vec<String> = items
            .iter()
            .filter(|item| item.change == Change::CloseApp)
            .filter_map(|item| item.detail.clone())
            .collect();
        let line = match step.step.kind.as_str() {
            "closeEverything" | "closeApps" if closes.is_empty() => continue,
            "closeEverything" | "closeApps" => match closes.len() {
                1 => format!("Close {}", closes[0]),
                n => format!("Close {n} apps and programs"),
            },
            _ if items.iter().any(|item| item.change == Change::Power) => step.name.clone(),
            _ if items.is_empty() => continue,
            _ => step.name.clone(),
        };
        if !(ticked && step.lead_in) {
            steps.push(line);
        }
        closing.extend(closes);
    }
    (steps, closing)
}

fn ticks_of(params: &Map<String, Value>) -> Ticks {
    let on = |key: &str| params.get(key).and_then(Value::as_bool).unwrap_or(true);
    Ticks {
        clean_up_first: on("cleanUpFirst"),
        close_everything_first: on("closeEverythingFirst"),
    }
}

/// A run that ends the user's work needs a yes: shows the box. Called by the worker.
pub fn ask(app: &AppHandle, request: RunRequest, plan: TaskPlan) {
    let state = app.state::<AppState>();
    let main = plan
        .steps
        .iter()
        .rev()
        .find(|step| !step.lead_in)
        .map(|step| step.step.clone());
    let kind = main.as_ref().map(|step| step.kind.clone()).unwrap_or_default();
    // The step's own ticks, else the last choice, else both on.
    let ticks = main
        .as_ref()
        .filter(|step| ENDS_SESSION.contains(&step.kind.as_str()))
        .map(|step| {
            let mut params = handyman_engine::last_settings(&lock(&state.store), &step.kind).unwrap_or_default();
            params.extend(step.params.clone());
            ticks_of(&params)
        });
    let single = plan.steps.iter().filter(|step| !step.lead_in).count() == 1;
    let name = main
        .as_ref()
        .and_then(|step| state.modules.action(&step.kind))
        .map(|action| action.name);
    let title = match name {
        Some(name) if single || request.task_id == ACTION => format!("{name}?"),
        _ => format!("Run {}?", plan.task_name),
    };
    let (steps, closing) = describe(&plan, ticks.is_some());
    let by_user = request.started_by.by_the_user();
    let id = state.confirm.next();
    *hold(&state.confirm.asking) = Some(Asking {
        id,
        title,
        task_name: plan.task_name.clone(),
        kind,
        started_by: request.started_by.as_str(),
        ticks,
        steps,
        closing,
        stage: if by_user {
            Stage::Ask
        } else {
            Stage::Countdown { ends_at: None }
        },
        request: Some(request),
        running: None,
    });
    open_window(app);
    changed(app);
    if !by_user {
        let app = app.clone();
        std::thread::spawn(move || count_down(&app, id));
    }
}

/// Counts down a run nobody started just now. It waits while the PC is in use.
fn count_down(app: &AppHandle, id: u64) {
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let state = app.state::<AppState>();
        let mut asking = hold(&state.confirm.asking);
        let Some(current) = asking.as_mut().filter(|asking| asking.id == id) else {
            return;
        };
        let Stage::Countdown { ends_at } = &mut current.stage else {
            return;
        };
        match ends_at {
            None => {
                let used_recently = ThisPc.idle_minutes().is_some_and(|idle| idle < RECENTLY_USED_MINUTES);
                if !used_recently {
                    *ends_at = Some(Timestamp::now() + COUNTDOWN);
                    drop(asking);
                    changed(app);
                }
            }
            Some(at) if Timestamp::now() >= *at => {
                drop(asking);
                go(app, id, None);
                return;
            }
            Some(_) => {}
        }
    }
}

/// Runs what the box asked about, with the user's ticks.
fn go(app: &AppHandle, id: u64, ticks: Option<Ticks>) {
    let state = app.state::<AppState>();
    let request = {
        let mut asking = hold(&state.confirm.asking);
        let Some(current) = asking.as_mut().filter(|asking| asking.id == id) else {
            return;
        };
        let Some(mut request) = current.request.take() else {
            return;
        };
        // A countdown that ran out goes with the ticks it showed.
        if let Some(ticks) = ticks.or(current.ticks) {
            current.ticks = Some(ticks);
            if let Err(error) = remember(app, &mut request, ticks) {
                log::warn!("the ticks couldn't be saved: {error}");
            }
        }
        current.stage = Stage::Working {
            progress: "Starting…".into(),
        };
        current.running = Some(request.task_id);
        request
    };
    changed(app);
    state.worker.queue_watched(RunRequest {
        confirmed: true,
        ..request
    });
}

/// Saves the ticks the user chose: into the task, or for an action run on its own, as
/// what it uses next time. Either way the run uses them now.
fn remember(app: &AppHandle, request: &mut RunRequest, ticks: Ticks) -> Result<(), String> {
    let state = app.state::<AppState>();
    let set = |params: &mut Map<String, Value>| {
        params.insert("cleanUpFirst".into(), ticks.clean_up_first.into());
        params.insert("closeEverythingFirst".into(), ticks.close_everything_first.into());
    };
    let store = lock(&state.store);
    // One choice for shut down, restart and sign out, wherever they start from.
    for kind in ENDS_SESSION {
        let mut last = handyman_engine::last_settings(&store, kind).map_err(|error| error.to_string())?;
        set(&mut last);
        set_last_settings(&store, kind, &last).map_err(|error| error.to_string())?;
    }
    if let Some(step) = request.action.as_mut() {
        set(&mut step.params);
        return Ok(());
    }
    let task = store
        .task(request.task_id)
        .map_err(|error| error.to_string())?
        .ok_or("The task was deleted.")?;
    let mut recipe = Recipe::from_json(&task.recipe).map_err(|error| error.to_string())?;
    let mut touched = false;
    for step in recipe
        .steps
        .iter_mut()
        .filter(|step| ENDS_SESSION.contains(&step.kind.as_str()))
    {
        if ticks_of(&step.params) != ticks {
            set(&mut step.params);
            touched = true;
        }
    }
    if touched {
        save_task(&store, &state.modules, Some(task.id), &recipe, Timestamp::now())
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// A shortcut set not to ask skips the box, so its run takes the ticks the box would have
/// shown: the step's own, else the last choice, else both on. They are written into the
/// task, as a yes in the box writes them.
pub fn settle_ticks(app: &AppHandle, task_id: i64) -> Result<(), String> {
    let state = app.state::<AppState>();
    let store = lock(&state.store);
    let Some(task) = store.task(task_id).map_err(|error| error.to_string())? else {
        return Ok(());
    };
    let mut recipe = Recipe::from_json(&task.recipe).map_err(|error| error.to_string())?;
    let mut touched = false;
    for step in recipe
        .steps
        .iter_mut()
        .filter(|step| ENDS_SESSION.contains(&step.kind.as_str()))
    {
        let mut params = handyman_engine::last_settings(&store, &step.kind).map_err(|error| error.to_string())?;
        params.extend(step.params.clone());
        let ticks = ticks_of(&params);
        for (key, on) in [
            ("cleanUpFirst", ticks.clean_up_first),
            ("closeEverythingFirst", ticks.close_everything_first),
        ] {
            if step.params.get(key).and_then(Value::as_bool) != Some(on) {
                step.params.insert(key.into(), on.into());
                touched = true;
            }
        }
    }
    if touched {
        save_task(&store, &state.modules, Some(task.id), &recipe, Timestamp::now())
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// The run the box was watching ended: the box closes. Its result shows as a notification.
pub fn finished(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut asking = hold(&state.confirm.asking);
    if asking.as_ref().is_some_and(|asking| asking.request.is_none()) {
        *asking = None;
        drop(asking);
        close_window(app);
    }
}

/// What the box shows now. `None` when it has nothing to ask.
#[tauri::command]
pub fn confirm_state(state: State<'_, AppState>) -> Option<Asking> {
    hold(&state.confirm.asking).clone()
}

/// Yes, with the ticks as the user left them.
#[tauri::command]
pub fn confirm_yes(app: AppHandle, id: u64, ticks: Option<Ticks>) {
    go(&app, id, ticks);
}

/// No, or Cancel before it started: nothing happens.
#[tauri::command]
pub fn confirm_no(app: AppHandle, state: State<'_, AppState>, id: u64) {
    let mut asking = hold(&state.confirm.asking);
    if asking
        .as_ref()
        .is_some_and(|asking| asking.id == id && asking.request.is_some())
    {
        *asking = None;
        drop(asking);
        close_window(&app);
    }
}

/// Snooze: asks again in 15 minutes.
#[tauri::command]
pub fn confirm_snooze(app: AppHandle, state: State<'_, AppState>, id: u64) {
    let request = {
        let mut asking = hold(&state.confirm.asking);
        match asking.as_mut().filter(|asking| asking.id == id) {
            Some(current) => {
                let request = current.request.take();
                *asking = None;
                request
            }
            None => None,
        }
    };
    close_window(&app);
    if let Some(request) = request {
        std::thread::spawn(move || {
            std::thread::sleep(SNOOZE);
            app.state::<AppState>().worker.queue(request);
        });
    }
}

/// An answer about apps that won't close.
#[tauri::command]
pub fn confirm_stuck(state: State<'_, AppState>, answer: Stuck) {
    if let Some(waiting) = hold(&state.confirm.waiting).take() {
        let _ = waiting.send(Reply::Stuck(answer));
    }
}

/// Cancel while it runs: in the last seconds, or while apps close. Anything not done yet
/// stays undone, and the PC stays on.
#[tauri::command]
pub fn confirm_cancel(state: State<'_, AppState>) {
    if let Some(waiting) = hold(&state.confirm.waiting).take() {
        let _ = waiting.send(Reply::Cancel);
    }
    let watching = hold(&state.confirm.asking).as_ref().and_then(|asking| asking.running);
    if let Some(task_id) = watching {
        state.worker.stop(task_id);
    }
}

/// The confirmation box as the person watching a run.
pub struct BoxPrompt {
    app: AppHandle,
    /// A countdown already gave the user a minute, so there is no second one.
    counted_down: bool,
}

impl BoxPrompt {
    pub fn new(app: AppHandle, started_by: StartedBy) -> Self {
        BoxPrompt {
            app,
            counted_down: !started_by.by_the_user(),
        }
    }

    /// Shows a stage in the box, opening it if a run without one needs it, such as
    /// closing apps from the Memory screen.
    fn show(&self, stage: Stage) {
        let state = self.app.state::<AppState>();
        {
            let mut asking = hold(&state.confirm.asking);
            match asking.as_mut() {
                Some(current) => current.stage = stage,
                None => {
                    *asking = Some(Asking {
                        id: state.confirm.next(),
                        title: "Closing apps".into(),
                        task_name: String::new(),
                        kind: "closeApps".into(),
                        started_by: "button",
                        ticks: None,
                        steps: Vec::new(),
                        closing: Vec::new(),
                        stage,
                        request: None,
                        running: state.worker.running(),
                    });
                }
            }
        }
        open_window(&self.app);
        changed(&self.app);
    }

    /// Waits for the box's answer, up to `limit`.
    fn wait(&self, limit: Duration) -> Option<Reply> {
        let state = self.app.state::<AppState>();
        let (answer, answers) = channel();
        *hold(&state.confirm.waiting) = Some(answer);
        let reply = answers.recv_timeout(limit).ok();
        hold(&state.confirm.waiting).take();
        reply
    }
}

impl Prompt for BoxPrompt {
    fn progress(&self, what: &str) {
        let state = self.app.state::<AppState>();
        if hold(&state.confirm.asking).is_none() {
            return;
        }
        self.show(Stage::Working {
            progress: what.to_string(),
        });
    }

    fn stuck(&self, apps: &[String]) -> Stuck {
        self.show(Stage::Stuck { apps: apps.to_vec() });
        let answer = match self.wait(STUCK_WAIT) {
            Some(Reply::Stuck(answer)) => answer,
            Some(Reply::Cancel) => Stuck::Cancel,
            None => Stuck::Leave,
        };
        self.show(Stage::Working {
            progress: "Closing apps…".into(),
        });
        answer
    }

    fn last_chance(&self, what: &str) -> bool {
        if self.counted_down {
            return true;
        }
        let words = match what {
            "Restart" => "Restarting",
            "Sign out" => "Signing out",
            _ => "Shutting down",
        };
        self.show(Stage::LastChance {
            what: words.into(),
            ends_at: Timestamp::now() + LAST_CHANCE,
        });
        !matches!(self.wait(LAST_CHANCE), Some(Reply::Cancel))
    }
}
