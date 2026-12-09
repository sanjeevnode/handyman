//! Running a task, from checks to the activity log.

use std::path::PathBuf;
use std::sync::Mutex;

use handyman_module::{Change, ItemOutcome, NeverTouch, PlanItem, Prompt, Registry, WorkContext};
use handyman_safety::big_change;
use handyman_store::{ActivityEntry, Outcome, RunRow, Sizes, Store, StoreError, TaskRow, Timestamp};
use handyman_tasks::{Recipe, Step, Trigger};
use serde::Serialize;

use crate::{
    Choices, EngineError, Machine, Result, StartedBy, StopFlag, TaskPlan, choices, lock, modules_on, never_touch_rules,
    plan_recipe, unmet_condition,
};

/// Activity lines are written in batches of this many, so a run that deletes thousands
/// of files doesn't write to the database once per file.
const BATCH: usize = 200;

/// The task id of a one-off action: no task has it, since ids start at 1.
pub const ACTION: i64 = 0;

/// A request to run a task, or one action on its own.
#[derive(Debug, Clone)]
pub struct RunRequest {
    /// The task, or [`ACTION`] for a one-off action.
    pub task_id: i64,
    /// A one-off action, such as Sleep from the quick menu, run as a task of one step
    /// with no saved task behind it. It is logged under the action's name.
    pub action: Option<Step>,
    pub started_by: StartedBy,
    /// A plan the user looked at in the preview and said yes to, less anything they
    /// unticked. The run acts on exactly these items and no others.
    pub approved: Option<TaskPlan>,
    /// The user said yes to shutting down or closing everything.
    pub confirmed: bool,
    /// Started by a keyboard shortcut set not to ask. It skips the confirmation box only
    /// if the task still says so when the run starts: its steps may have changed while
    /// the run waited for another to finish.
    pub dont_ask: bool,
}

impl RunRequest {
    pub fn new(task_id: i64, started_by: StartedBy) -> Self {
        RunRequest {
            task_id,
            started_by,
            action: None,
            approved: None,
            confirmed: false,
            dont_ask: false,
        }
    }

    /// One action on its own, such as a power button on the home screen.
    pub fn action(step: Step, started_by: StartedBy) -> Self {
        RunRequest {
            action: Some(step),
            ..RunRequest::new(ACTION, started_by)
        }
    }
}

/// What a run runs: a saved task, or one action on its own.
struct Source {
    task_id: Option<i64>,
    name: String,
    recipe: Recipe,
}

impl Source {
    fn task(task: &TaskRow) -> Result<Source> {
        Ok(Source {
            task_id: Some(task.id),
            name: task.name.clone(),
            recipe: Recipe::from_json(&task.recipe)?,
        })
    }

    fn action(step: &Step, registry: &Registry) -> Result<Source> {
        let action = registry
            .action(&step.kind)
            .ok_or_else(|| handyman_module::StepError::Unknown(step.kind.clone()))?;
        Ok(Source {
            task_id: None,
            name: action.name.to_string(),
            recipe: Recipe {
                format: handyman_tasks::FORMAT,
                name: action.name.to_string(),
                enabled: true,
                when: vec![Trigger::Button],
                conditions: Vec::new(),
                steps: vec![step.clone()],
                builtin: None,
            },
        })
    }
}

/// How a request to run went.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "result", rename_all = "camelCase")]
pub enum RunResult {
    /// It ran, or was skipped, failed or stopped. The run is in the activity log.
    Recorded { run: RunRow },
    /// It would remove much more than usual (the big-change check), so it waits for the
    /// user to look first. Nothing changed. A run the user didn't start records that it
    /// waited, in `run`.
    NeedsPreview { plan: TaskPlan, run: Option<RunRow> },
    /// It would end the user's work, so it needs a yes first. Nothing changed.
    NeedsConfirm { plan: TaskPlan },
    /// A new file started it and there was nothing to do yet, such as a download still
    /// going. Not recorded: a run for every file that arrives would bury the log.
    Quiet,
}

/// Runs tasks. Holds the database lock only for moments, never while files are scanned
/// or changed, so the window stays quick while a task runs.
pub struct Runner<'a> {
    pub store: &'a Mutex<Store>,
    pub registry: &'a Registry,
    pub machine: &'a dyn Machine,
    /// The person watching the run, if anyone is. See [`handyman_module::Prompt`].
    pub prompt: &'a dyn Prompt,
}

impl Runner<'_> {
    /// Runs one task. A problem before anything starts comes back as an `Err` when the
    /// user started the run (to show them); otherwise it is recorded as a failed run.
    pub fn run(&self, request: RunRequest, stop: &StopFlag) -> Result<RunResult> {
        let task = match &request.action {
            Some(step) => Source::action(step, self.registry)?,
            None => Source::task(
                &lock(self.store)
                    .task(request.task_id)?
                    .ok_or(EngineError::NoTask(request.task_id))?,
            )?,
        };
        let by_user = request.started_by.by_the_user();
        // Read fresh for every run, so a path added to the list a moment ago counts.
        let never_touch = never_touch_rules(&lock(self.store))?;
        let choices = choices(&lock(self.store))?;
        match self.prepare(&task, &request, stop, &never_touch, &choices) {
            Ok(Prepared::Act(plan)) if request.started_by == StartedBy::NewFile && plan.item_count() == 0 => {
                Ok(RunResult::Quiet)
            }
            Ok(Prepared::Act(plan)) => self.act(&task, request.started_by, &plan, stop, &never_touch, &choices),
            Ok(Prepared::Skip(why)) => self.record(&task, request.started_by, Outcome::Skipped, &why),
            Ok(Prepared::Confirm(plan)) => Ok(RunResult::NeedsConfirm { plan }),
            Ok(Prepared::Preview(plan)) if by_user => Ok(RunResult::NeedsPreview { plan, run: None }),
            Ok(Prepared::Preview(plan)) => {
                let why = match &plan.warning {
                    Some(warning) => format!("Waiting for you: {warning} Nothing was changed."),
                    None => "Waiting for you to look at the preview. Nothing was changed.".into(),
                };
                let RunResult::Recorded { run } = self.record(&task, request.started_by, Outcome::Skipped, &why)?
                else {
                    unreachable!("record always returns Recorded")
                };
                Ok(RunResult::NeedsPreview { plan, run: Some(run) })
            }
            Err(error @ EngineError::Store(_)) => Err(error),
            Err(error) if by_user => Err(error),
            Err(EngineError::Stopped) => self.record(
                &task,
                request.started_by,
                Outcome::Stopped,
                "Stopped before anything changed.",
            ),
            Err(error) => self.record(&task, request.started_by, Outcome::Failed, &error.to_string()),
        }
    }

    fn prepare(
        &self,
        task: &Source,
        request: &RunRequest,
        stop: &StopFlag,
        never_touch: &NeverTouch,
        choices: &Choices,
    ) -> Result<Prepared> {
        let recipe = &task.recipe;
        if !request.started_by.by_the_user()
            && let Some(why) = unmet_condition(&recipe.conditions, self.machine)
        {
            return Ok(Prepared::Skip(why));
        }

        let on = modules_on(&lock(self.store), self.registry)?;
        let is_on = |id: &str| on.contains(&id);
        let approved = request.approved.clone().filter(|plan| plan.task_id == task.task_id);
        let plan = match approved {
            Some(plan) => {
                // Steps whose module was turned off since the preview don't run.
                for step in &plan.steps {
                    self.registry.check_step(&step.step, is_on)?;
                }
                if let Some(id) = task.task_id {
                    lock(self.store).approve_preview(id, Timestamp::now())?;
                }
                plan
            }
            None => plan_recipe(
                self.registry,
                task.task_id,
                recipe,
                is_on,
                stop,
                never_touch,
                choices,
                Timestamp::now(),
            )?,
        };

        let confirmed = request.confirmed || (request.dont_ask && recipe.shortcut_dont_ask());
        if plan.needs_confirm() && !confirmed {
            return Ok(Prepared::Confirm(plan));
        }
        // A step that costs the user work afterwards waits for a look every time.
        if request.approved.is_none()
            && let Some(step) = plan
                .steps
                .iter()
                .find(|step| step.plan.ask_first && !step.plan.items.is_empty())
        {
            let warning = step.plan.warning.clone();
            let mut plan = plan;
            plan.warning = warning;
            return Ok(Prepared::Preview(plan));
        }
        // No preview is needed before a run: the safety checks in each module's plan, the
        // Recycle Bin for the user's own files and the activity log keep runs safe. The
        // one exception is the big-change check: much more than usual waits for a look.
        if plan.needs_preview() && request.approved.is_none() {
            let last_time = match task.task_id {
                Some(id) => lock(self.store).last_changed_bytes(id)?,
                None => None,
            };
            // Moves are left out: nothing is removed, and each can be undone.
            if let Some(warning) = big_change(plan.removed_bytes(), last_time) {
                let mut plan = plan;
                plan.warning = Some(warning);
                return Ok(Prepared::Preview(plan));
            }
        }
        Ok(Prepared::Act(plan))
    }

    /// Records a run that changed nothing.
    fn record(&self, task: &Source, started_by: StartedBy, outcome: Outcome, summary: &str) -> Result<RunResult> {
        let store = lock(self.store);
        let now = Timestamp::now();
        let id = store.start_run(task.task_id, &task.name, started_by.as_str(), now)?;
        store.finish_run(id, outcome, now, Sizes::default(), summary)?;
        let run = store.run(id)?.ok_or(EngineError::NoRun(id))?;
        Ok(RunResult::Recorded { run })
    }

    fn act(
        &self,
        task: &Source,
        started_by: StartedBy,
        plan: &TaskPlan,
        stop: &StopFlag,
        never_touch: &NeverTouch,
        choices: &Choices,
    ) -> Result<RunResult> {
        let run_id = lock(self.store).start_run(task.task_id, &task.name, started_by.as_str(), Timestamp::now())?;
        let mut log = Log::new(self.store, run_id);
        for step in &plan.steps {
            for skipped in &step.plan.skipped {
                log.skipped += 1;
                log.push(ActivityEntry {
                    kind: "skipped".into(),
                    path: skipped.path.as_ref().map(|path| path.display().to_string()),
                    detail: Some(skipped.why.clone()),
                    bytes: None,
                });
            }
        }

        let mut outcome = Outcome::Done;
        let mut failure = None;
        for planned in &plan.steps {
            if stop.is_stopped() {
                outcome = Outcome::Stopped;
                break;
            }
            if planned.plan.items.is_empty() {
                continue;
            }
            let Some(module) = self.registry.owner_of(&planned.step.kind) else {
                outcome = Outcome::Failed;
                failure = Some(format!("No module offers \"{}\".", planned.step.kind));
                break;
            };
            let items = &planned.plan.items;
            let cx = WorkContext {
                stop,
                conditions: &[],
                never_touch,
                now: Timestamp::now(),
                apps: &choices.apps,
                own_files: choices.own_files,
                prompt: self.prompt,
            };
            let result = module.act(&planned.step, items, &cx, &mut |index, item_outcome| {
                if let Some(item) = items.get(index) {
                    log.item(item, item_outcome);
                }
            });
            if let Err(message) = result {
                if planned.may_fail {
                    // Such as Clear Temp folder before a shut down: logged, and the run goes on.
                    log.failed += 1;
                    log.push(ActivityEntry {
                        kind: "failed".into(),
                        path: None,
                        detail: Some(format!("{} didn't finish: {message}", planned.name)),
                        bytes: None,
                    });
                    continue;
                }
                outcome = Outcome::Failed;
                failure = Some(message);
                break;
            }
            if stop.is_stopped() {
                outcome = Outcome::Stopped;
                break;
            }
        }

        let summary = log.summary(outcome, failure.as_deref());
        let sizes = Sizes {
            freed: log.freed,
            changed: log.changed,
        };
        log.flush();
        if let Some(error) = log.error.take() {
            return Err(error.into());
        }
        let store = lock(self.store);
        store.finish_run(run_id, outcome, Timestamp::now(), sizes, &summary)?;
        let run = store.run(run_id)?.ok_or(EngineError::NoRun(run_id))?;
        Ok(RunResult::Recorded { run })
    }
}

enum Prepared {
    Act(TaskPlan),
    Skip(String),
    Preview(TaskPlan),
    Confirm(TaskPlan),
}

/// Collects a run's activity lines and counts, and writes them in batches.
struct Log<'a> {
    store: &'a Mutex<Store>,
    run_id: i64,
    pending: Vec<ActivityEntry>,
    error: Option<StoreError>,
    freed: u64,
    /// The size of everything deleted, recycled or moved.
    changed: u64,
    done: Vec<(Change, usize)>,
    skipped: usize,
    failed: usize,
}

impl<'a> Log<'a> {
    fn new(store: &'a Mutex<Store>, run_id: i64) -> Self {
        Log {
            store,
            run_id,
            pending: Vec::new(),
            error: None,
            freed: 0,
            changed: 0,
            done: Vec::new(),
            skipped: 0,
            failed: 0,
        }
    }

    fn item(&mut self, item: &PlanItem, outcome: ItemOutcome) {
        let path = item.path.as_ref().map(|path| path.display().to_string());
        let entry = match outcome {
            ItemOutcome::Done { freed } => self.changed_entry(item, path, freed, None),
            ItemOutcome::Moved { to } => self.changed_entry(item, path, 0, Some(to)),
            ItemOutcome::Skipped(why) => {
                self.skipped += 1;
                ActivityEntry {
                    kind: "skipped".into(),
                    path,
                    detail: Some(why),
                    bytes: None,
                }
            }
            ItemOutcome::Failed(why) => {
                self.failed += 1;
                ActivityEntry {
                    kind: "failed".into(),
                    path,
                    detail: Some(why),
                    bytes: None,
                }
            }
            // Not a change of its own, so it isn't counted.
            ItemOutcome::Output(text) => ActivityEntry {
                kind: "output".into(),
                path: None,
                detail: Some(text),
                bytes: None,
            },
        };
        self.push(entry);
    }

    /// An item that was changed. A move's line says where the file went.
    fn changed_entry(
        &mut self,
        item: &PlanItem,
        path: Option<String>,
        freed: u64,
        moved_to: Option<PathBuf>,
    ) -> ActivityEntry {
        // A permanent delete changed what it freed. Anything else (the Recycle Bin, a
        // move) frees nothing but still changed the item's whole size.
        let changed = match item.change {
            Change::DeleteForever => freed,
            _ => item.bytes,
        };
        self.freed += freed;
        self.changed += changed;
        match self.done.iter_mut().find(|(change, _)| *change == item.change) {
            Some((_, count)) => *count += 1,
            None => self.done.push((item.change, 1)),
        }
        let detail = match item.change {
            Change::Move => moved_to
                .as_ref()
                .or(item.to.as_ref())
                .map(|to| to.display().to_string()),
            _ => item.detail.clone(),
        };
        ActivityEntry {
            kind: done_kind(item.change).into(),
            path,
            detail,
            bytes: Some(changed),
        }
    }

    fn push(&mut self, entry: ActivityEntry) {
        self.pending.push(entry);
        if self.pending.len() >= BATCH {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if self.pending.is_empty() || self.error.is_some() {
            return;
        }
        let result = lock(self.store).add_activity(self.run_id, Timestamp::now(), &self.pending);
        self.pending.clear();
        if let Err(error) = result {
            self.error = Some(error);
        }
    }

    /// One line for the activity list, such as "Deleted 412 items, 3 skipped".
    fn summary(&self, outcome: Outcome, failure: Option<&str>) -> String {
        let mut parts: Vec<String> = self
            .done
            .iter()
            .map(|(change, count)| done_words(*change, *count))
            .collect();
        if self.skipped > 0 {
            parts.push(format!("{} skipped", self.skipped));
        }
        if self.failed > 0 {
            parts.push(format!("{} failed", self.failed));
        }
        let what = if parts.is_empty() {
            "Nothing to do".to_string()
        } else {
            parts.join(", ")
        };
        match (outcome, failure) {
            // Nothing was changed before it failed: the failure says it all.
            (_, Some(failure)) if self.done.is_empty() && self.skipped == 0 => failure.to_string(),
            (_, Some(failure)) => format!("{failure} ({what})"),
            (Outcome::Stopped, None) => format!("Stopped. {what}"),
            _ => what,
        }
    }
}

fn done_kind(change: Change) -> &'static str {
    match change {
        Change::DeleteForever => "deleted",
        Change::ToRecycleBin => "recycled",
        Change::Move => "moved",
        Change::CloseApp => "closed",
        Change::RunCommand => "ran",
        Change::Power => "power",
    }
}

fn done_words(change: Change, count: usize) -> String {
    let plural = |one: &str, many: &str| {
        if count == 1 {
            format!("1 {one}")
        } else {
            format!("{count} {many}")
        }
    };
    match change {
        Change::DeleteForever => format!("Deleted {}", plural("item", "items")),
        Change::ToRecycleBin => format!("Sent {} to the Recycle Bin", plural("item", "items")),
        Change::Move => format!("Moved {}", plural("file", "files")),
        Change::CloseApp => format!("Closed {}", plural("app", "apps")),
        Change::RunCommand => format!("Ran {}", plural("command", "commands")),
        Change::Power => "Done".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;
    use crate::{save_task, set_module_on};
    use handyman_tasks::Condition;

    fn runner<'a>(store: &'a Mutex<Store>, registry: &'a Registry, machine: &'a FakeMachine) -> Runner<'a> {
        Runner {
            store,
            registry,
            machine,
            prompt: &handyman_module::Unseen,
        }
    }

    fn recorded(result: RunResult) -> RunRow {
        match result {
            RunResult::Recorded { run } => run,
            other => panic!("expected a recorded run, got {other:?}"),
        }
    }

    #[test]
    fn the_first_run_acts_straight_away() {
        let (store, registry, dir) = setup();
        let machine = FakeMachine::plugged_in();
        let files = make_files(dir.path(), &[("a.tmp", 10), ("b.tmp", 20)]);
        let recipe = delete_files_recipe(&dir.path().display().to_string());
        let task = save_task(&lock(&store), &registry, None, &recipe, now()).unwrap();

        let run = recorded(
            runner(&store, &registry, &machine)
                .run(RunRequest::new(task.id, StartedBy::Shortcut), &StopFlag::new())
                .unwrap(),
        );
        assert_eq!(run.outcome, Some(Outcome::Done));
        assert_eq!(run.freed_bytes, 30);
        assert!(files.iter().all(|file| !file.exists()));
    }

    #[test]
    fn a_checked_plan_deletes_exactly_what_was_approved() {
        let (store, registry, dir) = setup();
        let machine = FakeMachine::plugged_in();
        let files = make_files(dir.path(), &[("a.tmp", 10), ("b.tmp", 20), ("keep.tmp", 40)]);
        let recipe = delete_files_recipe(&dir.path().display().to_string());
        let task = save_task(&lock(&store), &registry, None, &recipe, now()).unwrap();
        let never_touch = crate::never_touch_rules(&lock(&store)).unwrap();
        let mut plan = plan_recipe(
            &registry,
            Some(task.id),
            &recipe,
            |_| true,
            &StopFlag::new(),
            &never_touch,
            &Choices::default(),
            now(),
        )
        .unwrap();
        assert_eq!(plan.item_count(), 3);
        assert!(files.iter().all(|file| file.exists()), "checking changes nothing");

        // A file that arrives after the check isn't in the approved plan.
        let late = make_files(dir.path(), &[("late.tmp", 5)]);
        plan.keep(&[crate::Kept::path(&files[2])]);
        let request = RunRequest {
            approved: Some(plan),
            ..RunRequest::new(task.id, StartedBy::Button)
        };
        let run = recorded(
            runner(&store, &registry, &machine)
                .run(request, &StopFlag::new())
                .unwrap(),
        );

        assert_eq!(run.outcome, Some(Outcome::Done));
        assert_eq!(run.freed_bytes, 30);
        assert_eq!(run.summary.as_deref(), Some("Deleted 2 items, 1 skipped"));
        assert!(!files[0].exists() && !files[1].exists());
        assert!(files[2].exists(), "unticked in the check");
        assert!(late[0].exists(), "not in the check");

        let log = lock(&store).activity(run.id).unwrap();
        let kinds: Vec<_> = log.iter().map(|line| line.entry.kind.as_str()).collect();
        assert_eq!(kinds, ["skipped", "deleted", "deleted"]);
    }

    #[test]
    fn a_scheduled_run_acts_without_asking() {
        let (store, registry, dir) = setup();
        let machine = FakeMachine::plugged_in();
        let files = make_files(dir.path(), &[("a.tmp", 10)]);
        let task = save_task(
            &lock(&store),
            &registry,
            None,
            &delete_files_recipe(&dir.path().display().to_string()),
            now(),
        )
        .unwrap();

        let run = recorded(
            runner(&store, &registry, &machine)
                .run(RunRequest::new(task.id, StartedBy::Schedule), &StopFlag::new())
                .unwrap(),
        );
        assert_eq!(run.outcome, Some(Outcome::Done));
        assert_eq!(run.started_by, "schedule");
        assert!(!files[0].exists());
    }

    #[test]
    fn conditions_hold_back_scheduled_runs_but_not_the_button() {
        let (store, registry, dir) = setup();
        let machine = FakeMachine {
            plugged_in: Some(false),
            idle_minutes: Some(0),
            free_gb: Some(100),
        };
        make_files(dir.path(), &[("a.tmp", 10)]);
        let mut recipe = delete_files_recipe(&dir.path().display().to_string());
        recipe.conditions = vec![Condition::PluggedIn];
        let task = save_task(&lock(&store), &registry, None, &recipe, now()).unwrap();
        let runner = runner(&store, &registry, &machine);

        let run = recorded(
            runner
                .run(RunRequest::new(task.id, StartedBy::Schedule), &StopFlag::new())
                .unwrap(),
        );
        assert_eq!(run.outcome, Some(Outcome::Skipped));
        assert!(run.summary.unwrap().contains("on battery"));

        let pressed = recorded(
            runner
                .run(RunRequest::new(task.id, StartedBy::Button), &StopFlag::new())
                .unwrap(),
        );
        assert_eq!(pressed.outcome, Some(Outcome::Done));
    }

    #[test]
    fn stop_leaves_the_rest_alone() {
        let (store, registry, dir) = setup();
        let machine = FakeMachine::plugged_in();
        let files = make_files(dir.path(), &[("a.tmp", 10), ("b.tmp", 10), ("c.tmp", 10)]);
        let task = save_task(
            &lock(&store),
            &registry,
            None,
            &delete_files_recipe(&dir.path().display().to_string()),
            now(),
        )
        .unwrap();

        // The fake module stops itself after the first file, as if Stop was pressed then.
        let stop = StopFlag::new();
        STOP_AFTER_ONE.with(|flag| flag.set(true));
        let run = recorded(
            runner(&store, &registry, &machine)
                .run(RunRequest::new(task.id, StartedBy::Button), &stop)
                .unwrap(),
        );
        STOP_AFTER_ONE.with(|flag| flag.set(false));

        assert_eq!(run.outcome, Some(Outcome::Stopped));
        assert_eq!(run.summary.as_deref(), Some("Stopped. Deleted 1 item"));
        assert_eq!(files.iter().filter(|file| file.exists()).count(), 2);
    }

    #[test]
    fn a_module_turned_off_fails_a_scheduled_run_and_refuses_the_button() {
        let (store, registry, dir) = setup();
        let machine = FakeMachine::plugged_in();
        let task = save_task(
            &lock(&store),
            &registry,
            None,
            &delete_files_recipe(&dir.path().display().to_string()),
            now(),
        )
        .unwrap();
        set_module_on(&lock(&store), "files", false).unwrap();
        let runner = runner(&store, &registry, &machine);

        assert!(matches!(
            runner.run(RunRequest::new(task.id, StartedBy::Button), &StopFlag::new()),
            Err(EngineError::Step(_))
        ));
        let run = recorded(
            runner
                .run(RunRequest::new(task.id, StartedBy::Schedule), &StopFlag::new())
                .unwrap(),
        );
        assert_eq!(run.outcome, Some(Outcome::Failed));
        assert!(run.summary.unwrap().contains("turned off"));
    }

    #[test]
    fn power_steps_need_a_yes() {
        let (store, registry, _dir) = setup();
        let machine = FakeMachine::plugged_in();
        let mut recipe = delete_files_recipe("C:\\a");
        recipe.steps = vec![serde_json::from_str(r#"{"type":"fakeShutDown"}"#).unwrap()];
        let task = save_task(&lock(&store), &registry, None, &recipe, now()).unwrap();
        let runner = runner(&store, &registry, &machine);

        let asked = runner
            .run(RunRequest::new(task.id, StartedBy::Button), &StopFlag::new())
            .unwrap();
        assert!(matches!(asked, RunResult::NeedsConfirm { .. }));
        let request = RunRequest {
            confirmed: true,
            ..RunRequest::new(task.id, StartedBy::Button)
        };
        let run = recorded(runner.run(request, &StopFlag::new()).unwrap());
        assert_eq!(run.summary.as_deref(), Some("Done"));
    }

    #[test]
    fn a_shortcut_skips_the_box_only_while_its_task_says_so() {
        let (store, registry, _dir) = setup();
        let machine = FakeMachine::plugged_in();
        let mut recipe = delete_files_recipe("C:\\a");
        recipe.steps = vec![serde_json::from_str(r#"{"type":"fakeShutDown"}"#).unwrap()];
        recipe.when = vec![handyman_tasks::Trigger::Shortcut {
            keys: "Ctrl+Alt+S".into(),
            dont_ask: false,
        }];
        let task = save_task(&lock(&store), &registry, None, &recipe, now()).unwrap();
        let runner = runner(&store, &registry, &machine);
        let pressed = || RunRequest {
            dont_ask: true,
            ..RunRequest::new(task.id, StartedBy::Shortcut)
        };

        // Not set in the task: the box shows, whatever the key press thought.
        let asked = runner.run(pressed(), &StopFlag::new()).unwrap();
        assert!(matches!(asked, RunResult::NeedsConfirm { .. }));

        crate::set_shortcut_dont_ask(&lock(&store), &registry, task.id, true, now()).unwrap();
        let run = recorded(runner.run(pressed(), &StopFlag::new()).unwrap());
        assert_eq!(run.summary.as_deref(), Some("Done"));

        // The steps changed while the press waited: it asks again.
        let mut restart = Recipe::from_json(&lock(&store).task(task.id).unwrap().unwrap().recipe).unwrap();
        restart.steps = vec![serde_json::from_str(r#"{"type":"fakeRestart"}"#).unwrap()];
        save_task(&lock(&store), &registry, Some(task.id), &restart, now()).unwrap();
        let asked = runner.run(pressed(), &StopFlag::new()).unwrap();
        assert!(matches!(asked, RunResult::NeedsConfirm { .. }));
    }

    #[test]
    fn a_one_off_action_runs_and_is_logged_under_its_name() {
        let (store, registry, _dir) = setup();
        let machine = FakeMachine::plugged_in();
        let runner = runner(&store, &registry, &machine);
        let shut_down = || {
            RunRequest::action(
                serde_json::from_str(r#"{"type":"fakeShutDown"}"#).unwrap(),
                StartedBy::Button,
            )
        };

        let asked = runner.run(shut_down(), &StopFlag::new()).unwrap();
        let RunResult::NeedsConfirm { plan } = asked else {
            panic!("a shut down needs a yes: {asked:?}")
        };
        assert_eq!(plan.task_id, None);
        let request = RunRequest {
            confirmed: true,
            ..shut_down()
        };
        let run = recorded(runner.run(request, &StopFlag::new()).unwrap());
        assert_eq!((run.task_id, run.task_name.as_deref()), (None, Some("Shut down")));
        assert_eq!(run.summary.as_deref(), Some("Done"));

        let unknown = RunRequest::action(Step::new("fly"), StartedBy::Button);
        assert!(matches!(
            runner.run(unknown, &StopFlag::new()),
            Err(EngineError::Step(_))
        ));
    }

    #[test]
    fn a_much_bigger_run_than_usual_waits_for_a_look() {
        const GB: u64 = 1024 * 1024 * 1024;
        let (store, registry, dir) = setup();
        let machine = FakeMachine::plugged_in();
        let mut recipe = delete_files_recipe(&dir.path().display().to_string());
        recipe.steps[0].params.insert("scale".into(), GB.into());
        let task = save_task(&lock(&store), &registry, None, &recipe, now()).unwrap();
        let runner = runner(&store, &registry, &machine);

        // Usual: 1 "GB".
        make_files(dir.path(), &[("a.tmp", 1)]);
        let run = recorded(
            runner
                .run(RunRequest::new(task.id, StartedBy::Schedule), &StopFlag::new())
                .unwrap(),
        );
        assert_eq!((run.outcome, run.changed_bytes), (Some(Outcome::Done), GB));

        // Then 6 "GB": more than 5 times last time.
        make_files(dir.path(), &[("b.tmp", 6)]);
        let result = runner
            .run(RunRequest::new(task.id, StartedBy::Schedule), &StopFlag::new())
            .unwrap();
        let RunResult::NeedsPreview { plan, run: Some(run) } = result else {
            panic!("expected a logged wait, got {result:?}")
        };
        assert!(
            plan.warning
                .as_deref()
                .unwrap()
                .contains("much more than last time (1.0 GB)")
        );
        assert!(
            run.summary
                .unwrap()
                .starts_with("Waiting for you: This run would remove 6.0 GB")
        );
        assert!(dir.path().join("b.tmp").exists());

        // The user looks and says yes.
        let request = RunRequest {
            approved: Some(plan),
            ..RunRequest::new(task.id, StartedBy::Button)
        };
        let run = recorded(runner.run(request, &StopFlag::new()).unwrap());
        assert_eq!(run.freed_bytes, 6 * GB);
        assert!(!dir.path().join("b.tmp").exists());
    }

    #[test]
    fn a_step_that_asks_first_waits_for_a_look_every_time() {
        let (store, registry, dir) = setup();
        let machine = FakeMachine::plugged_in();
        let mut recipe = delete_files_recipe(&dir.path().display().to_string());
        recipe.steps[0].params.insert("askFirst".into(), true.into());
        let task = save_task(&lock(&store), &registry, None, &recipe, now()).unwrap();
        let runner = runner(&store, &registry, &machine);
        make_files(dir.path(), &[("a.tmp", 1)]);

        let mut looked_at = None;
        for started_by in [StartedBy::Schedule, StartedBy::Button] {
            let result = runner
                .run(RunRequest::new(task.id, started_by), &StopFlag::new())
                .unwrap();
            let RunResult::NeedsPreview { plan, .. } = result else {
                panic!("expected a wait, got {result:?}")
            };
            assert_eq!(
                plan.warning.as_deref(),
                Some("Every project needs setting up again afterwards.")
            );
            assert!(dir.path().join("a.tmp").exists());
            looked_at = Some(plan);
        }

        // Looked at, it runs.
        let request = RunRequest {
            approved: looked_at,
            ..RunRequest::new(task.id, StartedBy::Button)
        };
        let run = recorded(runner.run(request, &StopFlag::new()).unwrap());
        assert_eq!(run.outcome, Some(Outcome::Done));
        assert!(!dir.path().join("a.tmp").exists());
    }

    #[test]
    fn the_never_touch_list_counts_from_the_next_run() {
        let (store, registry, dir) = setup();
        let machine = FakeMachine::plugged_in();
        let files = make_files(dir.path(), &[("a.tmp", 10), ("keep.tmp", 10)]);
        let task = save_task(
            &lock(&store),
            &registry,
            None,
            &delete_files_recipe(&dir.path().display().to_string()),
            now(),
        )
        .unwrap();
        crate::add_never_touch(&lock(&store), &files[1]).unwrap();

        let run = recorded(
            runner(&store, &registry, &machine)
                .run(RunRequest::new(task.id, StartedBy::Button), &StopFlag::new())
                .unwrap(),
        );
        assert_eq!(run.summary.as_deref(), Some("Deleted 1 item, 1 skipped"));
        assert!(files[1].exists());
        let log = lock(&store).activity(run.id).unwrap();
        assert_eq!(log[0].entry.detail.as_deref(), Some("On your never-touch list."));
    }

    #[test]
    fn a_new_file_run_with_nothing_to_do_leaves_no_record() {
        let (store, registry, dir) = setup();
        let machine = FakeMachine::plugged_in();
        let task = save_task(
            &lock(&store),
            &registry,
            None,
            &delete_files_recipe(&dir.path().display().to_string()),
            now(),
        )
        .unwrap();
        let run = |started_by| {
            runner(&store, &registry, &machine)
                .run(RunRequest::new(task.id, started_by), &StopFlag::new())
                .unwrap()
        };

        assert!(matches!(run(StartedBy::NewFile), RunResult::Quiet));
        assert!(lock(&store).last_run(task.id).unwrap().is_none());

        make_files(dir.path(), &[("a.tmp", 10)]);
        assert_eq!(recorded(run(StartedBy::NewFile)).outcome, Some(Outcome::Done));
        // The button still records that there was nothing to do.
        assert_eq!(
            recorded(run(StartedBy::Button)).summary.as_deref(),
            Some("Nothing to do")
        );
    }

    #[test]
    fn a_missing_task_is_an_error() {
        let (store, registry, _dir) = setup();
        let machine = FakeMachine::plugged_in();
        let result = runner(&store, &registry, &machine).run(RunRequest::new(99, StartedBy::Button), &StopFlag::new());
        assert!(matches!(result, Err(EngineError::NoTask(99))));
    }
}
