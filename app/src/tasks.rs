//! Commands for tasks, runs and the activity log.

use handyman_engine::{
    Kept, RunRequest, RunResult, StartedBy, StopFlag, TaskPlan, Undone, choices, duplicate_task, lock, modules_on,
    never_touch_rules, plan_recipe, save_task, set_task_enabled, undo_activity,
};
use handyman_ops::SystemRecycleBin;
use handyman_scheduler::next_after;
use handyman_store::{ActivityRow, RunRow, Store, TaskRow, Timestamp};
use handyman_tasks::{Recipe, Trigger};
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::AppState;

type Answer<T> = Result<T, String>;

fn text(error: impl ToString) -> String {
    error.to_string()
}

/// A task as the Tasks screen shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskView {
    id: i64,
    name: String,
    enabled: bool,
    /// None if the saved recipe can't be read; `problem` then says why.
    recipe: Option<Recipe>,
    /// Why it can't run as it is, such as a module that's turned off.
    problem: Option<String>,
    /// Why a run is waiting for the user to check it, such as being much bigger than usual.
    waiting: Option<String>,
    last_run: Option<RunRow>,
    /// The next scheduled time, for tasks with a schedule.
    next_run: Option<Timestamp>,
    /// Queued or running now.
    busy: bool,
    created_at: Timestamp,
    updated_at: Timestamp,
}

fn view(state: &AppState, store: &Store, task: TaskRow) -> Answer<TaskView> {
    let on = modules_on(store, &state.modules).map_err(text)?;
    let (recipe, problem) = match Recipe::from_json(&task.recipe) {
        Ok(recipe) => {
            let problem = state
                .modules
                .check_recipe(&recipe, |id| on.contains(&id))
                .err()
                .map(text);
            (Some(recipe), problem)
        }
        Err(error) => (None, Some(format!("This task can't be read: {error}."))),
    };
    let problem = problem.or_else(|| {
        task.enabled
            .then(|| {
                state
                    .shortcuts
                    .problem(task.id)
                    .or_else(|| state.watch.problem(task.id))
            })
            .flatten()
    });
    let now = Timestamp::now().to_zoned_datetime(TimeZone::try_system().unwrap_or(TimeZone::UTC));
    let next_run = recipe
        .iter()
        .flat_map(|recipe| &recipe.when)
        .filter_map(|trigger| match trigger {
            Trigger::Schedule(schedule) => next_after(schedule, &now),
            _ => None,
        })
        .min()
        .map(|at| at.timestamp());
    Ok(TaskView {
        id: task.id,
        name: task.name,
        enabled: task.enabled,
        recipe,
        problem,
        waiting: state
            .worker
            .previews()
            .get(&task.id)
            .and_then(|plan| plan.warning.clone()),
        last_run: store.last_run(task.id).map_err(text)?,
        next_run: next_run.filter(|_| task.enabled),
        busy: state.worker.busy_with(task.id),
        created_at: task.created_at,
        updated_at: task.updated_at,
    })
}

/// Every task, by name.
#[tauri::command]
pub fn tasks_list(state: State<'_, AppState>) -> Answer<Vec<TaskView>> {
    let store = lock(&state.store);
    let tasks = store.tasks().map_err(text)?;
    tasks.into_iter().map(|task| view(&state, &store, task)).collect()
}

/// One task.
#[tauri::command]
pub fn task_get(state: State<'_, AppState>, id: i64) -> Answer<TaskView> {
    let store = lock(&state.store);
    let task = store.task(id).map_err(text)?.ok_or("That task no longer exists.")?;
    view(&state, &store, task)
}

/// Saves a task: new when `id` is missing, otherwise over the existing one.
#[tauri::command]
pub fn task_save(app: AppHandle, state: State<'_, AppState>, id: Option<i64>, recipe: Recipe) -> Answer<TaskView> {
    let task = save_task(&lock(&state.store), &state.modules, id, &recipe, Timestamp::now()).map_err(text)?;
    state.worker.previews().remove(&task.id);
    crate::tasks_changed(&app);
    view(&state, &lock(&state.store), task)
}

/// Makes a copy of a task, turned off and without its shortcut, and returns the copy.
#[tauri::command]
pub fn task_duplicate(app: AppHandle, state: State<'_, AppState>, id: i64) -> Answer<TaskView> {
    let task = duplicate_task(&lock(&state.store), &state.modules, id, Timestamp::now()).map_err(text)?;
    crate::tasks_changed(&app);
    view(&state, &lock(&state.store), task)
}

/// Deletes a task. Its runs stay in the activity log.
#[tauri::command]
pub fn task_delete(app: AppHandle, state: State<'_, AppState>, id: i64) -> Answer<()> {
    if state.worker.busy_with(id) {
        return Err("This task is running. Stop it first.".into());
    }
    lock(&state.store).delete_task(id).map_err(text)?;
    state.worker.previews().remove(&id);
    crate::tasks_changed(&app);
    Ok(())
}

/// Turns a task on or off.
#[tauri::command]
pub fn task_set_enabled(app: AppHandle, state: State<'_, AppState>, id: i64, enabled: bool) -> Answer<TaskView> {
    let task = set_task_enabled(&lock(&state.store), id, enabled, Timestamp::now()).map_err(text)?;
    crate::tasks_changed(&app);
    view(&state, &lock(&state.store), task)
}

/// The user's answer on the Preview screen.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    /// Items the user unticked, to leave as they are.
    #[serde(default)]
    keep: Vec<Kept>,
}

/// Runs a task now and waits for the result. With `approve`, acts on the preview the user
/// just looked at, less what they unticked, and nothing else.
#[tauri::command]
pub async fn task_run(
    state: State<'_, AppState>,
    id: i64,
    approve: Option<Approval>,
    confirmed: Option<bool>,
) -> Answer<RunResult> {
    let approved = match approve {
        None => None,
        Some(approval) => {
            let mut plan = state
                .worker
                .previews()
                .remove(&id)
                .ok_or("That preview is out of date. Open the preview again to see what's there now.")?;
            plan.keep(&approval.keep);
            Some(plan)
        }
    };
    let request = RunRequest {
        approved,
        confirmed: confirmed.unwrap_or(false),
        ..RunRequest::new(id, StartedBy::Button)
    };
    let watched = request.confirmed;
    let answer = state.worker.submit(request, watched);
    tauri::async_runtime::spawn_blocking(move || answer.recv())
        .await
        .map_err(text)?
        .map_err(|_| "Handyman's worker stopped. Restart Handyman.".to_string())?
}

/// Makes a fresh preview of a task, without running it.
#[tauri::command]
pub async fn task_preview(app: AppHandle, id: i64) -> Answer<TaskPlan> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let (task, on, never_touch, choices) = {
            let store = lock(&state.store);
            let task = store.task(id).map_err(text)?.ok_or("That task no longer exists.")?;
            let on = modules_on(&store, &state.modules).map_err(text)?;
            (
                task,
                on,
                never_touch_rules(&store).map_err(text)?,
                choices(&store).map_err(text)?,
            )
        };
        let recipe = Recipe::from_json(&task.recipe).map_err(text)?;
        let plan = plan_recipe(
            &state.modules,
            Some(id),
            &recipe,
            |module| on.contains(&module),
            &StopFlag::new(),
            &never_touch,
            &choices,
            Timestamp::now(),
        )
        .map_err(text)?;
        state.worker.previews().insert(id, plan.clone());
        Ok(plan)
    })
    .await
    .map_err(text)?
}

/// The preview waiting for a task, if a run stopped for one.
#[tauri::command]
pub fn task_waiting_preview(state: State<'_, AppState>, id: i64) -> Option<TaskPlan> {
    state.worker.previews().get(&id).cloned()
}

/// Presses Stop on a running task. Returns false if it wasn't running.
#[tauri::command]
pub fn task_stop(state: State<'_, AppState>, id: i64) -> bool {
    state.worker.stop(id)
}

/// Runs, newest first. Pass the oldest id you have as `before` for the next page.
#[tauri::command]
pub fn runs_list(state: State<'_, AppState>, before: Option<i64>, limit: Option<u32>) -> Answer<Vec<RunRow>> {
    lock(&state.store)
        .runs(limit.unwrap_or(50).min(500), before)
        .map_err(text)
}

/// One run's activity, in order.
#[tauri::command]
pub fn run_activity(state: State<'_, AppState>, id: i64) -> Answer<Vec<ActivityRow>> {
    lock(&state.store).activity(id).map_err(text)
}

/// How an undo went, with one line to show.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoAnswer {
    #[serde(flatten)]
    undone: Undone,
    sentence: String,
}

/// Undoes lines of the activity log: moved files go back, and things sent to the Recycle
/// Bin come back out. Lines that can't be undone say why.
#[tauri::command]
pub async fn activity_undo(app: AppHandle, ids: Vec<i64>) -> Answer<UndoAnswer> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let undone = undo_activity(&state.store, &SystemRecycleBin, &ids, Timestamp::now()).map_err(text)?;
        Ok(UndoAnswer {
            sentence: undone.sentence(),
            undone,
        })
    })
    .await
    .map_err(text)?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    freed_this_month: u64,
    /// Space freed in each of the last eight weeks, Monday to Sunday in local time, oldest
    /// first. The last is this week so far.
    freed_by_week: Vec<u64>,
}

/// How many weeks Home's chart shows.
const WEEKS: i64 = 8;

/// Totals for Home and the top of the Activity screen.
#[tauri::command]
pub fn activity_totals(state: State<'_, AppState>) -> Answer<Totals> {
    let zone = TimeZone::try_system().unwrap_or(TimeZone::UTC);
    let now = Timestamp::now().to_zoned_datetime(zone.clone());
    let today = now.date();
    let month_start = today.first_of_month().to_zoned_datetime(zone.clone()).map_err(text)?;
    let monday = today
        .checked_sub(jiff::Span::new().days(i64::from(today.weekday().to_monday_zero_offset())))
        .map_err(text)?;
    let store = lock(&state.store);
    let mut freed_by_week = Vec::with_capacity(WEEKS as usize);
    for back in (0..WEEKS).rev() {
        let start = monday.checked_sub(jiff::Span::new().weeks(back)).map_err(text)?;
        let end = start.checked_add(jiff::Span::new().weeks(1)).map_err(text)?;
        let from = start.to_zoned_datetime(zone.clone()).map_err(text)?.timestamp();
        let to = end.to_zoned_datetime(zone.clone()).map_err(text)?.timestamp();
        freed_by_week.push(store.freed_between(from, to).map_err(text)?);
    }
    Ok(Totals {
        freed_this_month: store.freed_since(month_start.timestamp()).map_err(text)?,
        freed_by_week,
    })
}
