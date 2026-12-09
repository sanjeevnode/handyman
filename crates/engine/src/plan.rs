//! A task's plan: what each step would change. Making one changes nothing.

use std::path::PathBuf;

use handyman_module::{Guard, NeverTouch, Registry, SkippedItem, StepError, StepPlan, StopFlag, WorkContext};
use handyman_store::Timestamp;
use handyman_tasks::{Recipe, Step};
use serde::{Deserialize, Serialize};

use crate::{Choices, EngineError, Result};

/// One step's part of a plan.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedStep {
    /// The step as it was when planned. Acting uses these settings, so what runs is
    /// what was previewed even if the task is edited in between.
    pub step: Step,
    /// The action's name, such as "Clear Temp files".
    pub name: String,
    pub guard: Guard,
    /// Runs first for the step after it, such as Clear Temp folder before a shut down.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub lead_in: bool,
    /// A lead-in that may fail without stopping the run: it is logged, and the run goes on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub may_fail: bool,
    #[serde(flatten)]
    pub plan: StepPlan,
}

/// What a task would do, step by step.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskPlan {
    pub task_id: Option<i64>,
    pub task_name: String,
    pub made_at: Timestamp,
    pub steps: Vec<PlannedStep>,
    /// Why this plan waits for the user even though the task was approved before, such
    /// as "This run would remove 25 GB, much more than last time (1.2 GB)…".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

/// An item the user unticked in a preview. `modified` tells apart two items with the same
/// path, such as a file deleted twice that is in the Recycle Bin twice.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    pub path: PathBuf,
    #[serde(default)]
    pub modified: Option<Timestamp>,
}

impl Kept {
    /// Every item at `path`.
    pub fn path(path: impl Into<PathBuf>) -> Self {
        Kept {
            path: path.into(),
            modified: None,
        }
    }

    fn matches(&self, item: &handyman_module::PlanItem) -> bool {
        item.path.as_ref() == Some(&self.path) && (self.modified.is_none() || self.modified == item.modified)
    }
}

impl TaskPlan {
    pub fn item_count(&self) -> usize {
        self.steps.iter().map(|step| step.plan.items.len()).sum()
    }

    pub fn total_bytes(&self) -> u64 {
        self.steps.iter().map(|step| step.plan.total_bytes()).sum()
    }

    /// What it would delete, for good or to the Recycle Bin. Moves don't count.
    pub fn removed_bytes(&self) -> u64 {
        self.steps.iter().map(|step| step.plan.removed_bytes()).sum()
    }

    /// It deletes or moves something, so the user sees it first. A lead-in, such as
    /// "Clear Temp folder" before a shut down, never holds a run back for a look.
    pub fn needs_preview(&self) -> bool {
        self.steps
            .iter()
            .any(|step| !step.lead_in && step.guard == Guard::Preview && !step.plan.items.is_empty())
    }

    /// It ends the user's work (shut down, close everything), so it needs a yes first.
    pub fn needs_confirm(&self) -> bool {
        self.steps
            .iter()
            .any(|step| step.guard == Guard::Confirm && !step.plan.items.is_empty())
    }

    /// Leaves out the items at these paths, the ones the user unticked in the preview.
    /// They are listed as skipped instead, so the activity log says why they stayed.
    pub fn keep(&mut self, unticked: &[Kept]) {
        for step in &mut self.steps {
            let (kept, rest) = std::mem::take(&mut step.plan.items)
                .into_iter()
                .partition(|item| unticked.iter().any(|kept| kept.matches(item)));
            step.plan.items = rest;
            step.plan
                .skipped
                .extend(kept.into_iter().map(|item: handyman_module::PlanItem| SkippedItem {
                    path: item.path,
                    why: "You chose to keep this.".into(),
                }));
        }
    }
}

/// Plans every step of a recipe. Changes nothing.
#[allow(clippy::too_many_arguments)] // Each is a separate input the plan needs.
pub fn plan_recipe(
    registry: &Registry,
    task_id: Option<i64>,
    recipe: &Recipe,
    is_on: impl Fn(&str) -> bool,
    stop: &StopFlag,
    never_touch: &NeverTouch,
    choices: &Choices,
    now: Timestamp,
) -> Result<TaskPlan> {
    registry.check_recipe(recipe, &is_on)?;
    let cx = WorkContext {
        stop,
        conditions: &recipe.conditions,
        never_touch,
        now,
        apps: &choices.apps,
        own_files: choices.own_files,
        prompt: &handyman_module::Unseen,
    };
    let mut steps = Vec::with_capacity(recipe.steps.len());
    for (index, step) in recipe.steps.iter().enumerate() {
        let unknown = || StepError::Unknown(step.kind.clone());
        let module = registry.owner_of(&step.kind).ok_or_else(unknown)?;
        for lead in module.lead_ins(step) {
            let earlier = recipe.steps[..index].iter().any(|before| before.kind == lead.step.kind);
            // A lead-in whose module is off is left out; any other problem is a bug.
            if earlier || registry.check_step(&lead.step, &is_on).is_err() {
                continue;
            }
            steps.push(plan_step(registry, &lead.step, &cx, true, !lead.must_finish)?);
            if stop.is_stopped() {
                return Err(EngineError::Stopped);
            }
        }
        steps.push(plan_step(registry, step, &cx, false, false)?);
        if stop.is_stopped() {
            return Err(EngineError::Stopped);
        }
    }
    Ok(TaskPlan {
        task_id,
        task_name: recipe.name.clone(),
        made_at: now,
        steps,
        warning: None,
    })
}

fn plan_step(
    registry: &Registry,
    step: &Step,
    cx: &WorkContext<'_>,
    lead_in: bool,
    may_fail: bool,
) -> Result<PlannedStep> {
    let unknown = || StepError::Unknown(step.kind.clone());
    let module = registry.owner_of(&step.kind).ok_or_else(unknown)?;
    let action = registry.action(&step.kind).ok_or_else(unknown)?;
    let plan = match module.plan(step, cx) {
        Ok(plan) => plan,
        // A lead-in that may fail doesn't stop the run: it is logged and left out.
        Err(error) if may_fail => StepPlan {
            skipped: vec![SkippedItem {
                path: None,
                why: format!("{} didn't run: {error}", action.name),
            }],
            ..StepPlan::default()
        },
        Err(error) => return Err(EngineError::Plan(error)),
    };
    Ok(PlannedStep {
        step: step.clone(),
        name: action.name.to_string(),
        guard: action.guard,
        lead_in,
        may_fail,
        plan,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

    #[test]
    fn an_unticked_item_is_told_apart_by_its_time() {
        use handyman_module::{Change, PlanItem};
        let item = |when: &str| {
            let mut item = PlanItem::path(Change::DeleteForever, "/bin/report.docx", "Recycle Bin", 1);
            item.modified = Some(when.parse().unwrap());
            item
        };
        let (monday, friday) = (item("2026-11-02T09:00:00Z"), item("2026-11-06T09:00:00Z"));
        let only_friday = Kept {
            path: "/bin/report.docx".into(),
            modified: friday.modified,
        };
        assert!(only_friday.matches(&friday) && !only_friday.matches(&monday));
        assert!(Kept::path("/bin/report.docx").matches(&monday));
        let from_ui: Kept =
            serde_json::from_str(r#"{"path":"/bin/report.docx","modified":"2026-11-06T09:00:00Z"}"#).unwrap();
        assert_eq!(from_ui, only_friday);
    }

    #[test]
    fn plans_without_changing_anything() {
        let (_store, registry, dir) = setup();
        let files = make_files(dir.path(), &[("a.tmp", 10), ("b.tmp", 20)]);
        let recipe = delete_files_recipe(&dir.path().display().to_string());
        let plan = plan_recipe(
            &registry,
            None,
            &recipe,
            |_| true,
            &StopFlag::new(),
            &NeverTouch::empty(),
            &Choices::default(),
            now(),
        )
        .unwrap();
        assert_eq!((plan.item_count(), plan.total_bytes()), (2, 30));
        assert!(plan.needs_preview());
        assert!(!plan.needs_confirm());
        assert!(files.iter().all(|file| file.exists()));
    }

    fn plan_shut_down(recipe: &Recipe, is_on: impl Fn(&str) -> bool) -> TaskPlan {
        let (_store, registry, _dir) = setup();
        plan_recipe(
            &registry,
            None,
            recipe,
            is_on,
            &StopFlag::new(),
            &NeverTouch::empty(),
            &Choices::default(),
            now(),
        )
        .unwrap()
    }

    #[test]
    fn a_lead_in_runs_first_and_never_holds_the_run_for_a_look() {
        let dir = tempfile::tempdir().unwrap();
        make_files(dir.path(), &[("a.tmp", 10)]);
        let plan = plan_shut_down(&shut_down_recipe(&dir.path().display().to_string()), |_| true);
        let kinds: Vec<(&str, bool, bool)> = plan
            .steps
            .iter()
            .map(|step| (step.step.kind.as_str(), step.lead_in, step.may_fail))
            .collect();
        assert_eq!(kinds, [("deleteFiles", true, true), ("fakeShutDown", false, false)]);
        assert_eq!(plan.item_count(), 2);
        assert!(!plan.needs_preview());
        assert!(plan.needs_confirm());
    }

    #[test]
    fn a_lead_in_that_may_fail_is_logged_and_the_run_goes_on() {
        let plan = plan_shut_down(&shut_down_recipe("/no/such/folder"), |_| true);
        assert_eq!(plan.steps.len(), 2);
        let why = &plan.steps[0].plan.skipped[0].why;
        assert!(why.starts_with("Delete files didn't run: "), "{why}");
        assert_eq!(plan.steps[1].plan.items.len(), 1);
    }

    #[test]
    fn a_lead_in_is_left_out_when_its_module_is_off_or_the_task_already_has_it() {
        let off = plan_shut_down(&shut_down_recipe("/no/such/folder"), |id| id != "files");
        assert_eq!(off.steps.len(), 1);

        let dir = tempfile::tempdir().unwrap();
        let mut both = delete_files_recipe(&dir.path().display().to_string());
        both.steps.extend(shut_down_recipe("/no/such/folder").steps);
        let plan = plan_shut_down(&both, |_| true);
        let kinds: Vec<&str> = plan.steps.iter().map(|step| step.step.kind.as_str()).collect();
        assert_eq!(kinds, ["deleteFiles", "fakeShutDown"]);
        assert!(plan.steps.iter().all(|step| !step.lead_in));
    }

    #[test]
    fn unticked_items_are_kept() {
        let (_store, registry, dir) = setup();
        let files = make_files(dir.path(), &[("a.tmp", 10), ("b.tmp", 20)]);
        let recipe = delete_files_recipe(&dir.path().display().to_string());
        let mut plan = plan_recipe(
            &registry,
            None,
            &recipe,
            |_| true,
            &StopFlag::new(),
            &NeverTouch::empty(),
            &Choices::default(),
            now(),
        )
        .unwrap();
        plan.keep(&[Kept::path(&files[1])]);
        assert_eq!((plan.item_count(), plan.total_bytes()), (1, 10));
        assert_eq!(plan.steps[0].plan.skipped[0].why, "You chose to keep this.");
    }

    #[test]
    fn a_module_that_is_off_cannot_plan() {
        let (_store, registry, dir) = setup();
        let recipe = delete_files_recipe(&dir.path().display().to_string());
        let result = plan_recipe(
            &registry,
            None,
            &recipe,
            |id| id != "files",
            &StopFlag::new(),
            &NeverTouch::empty(),
            &Choices::default(),
            now(),
        );
        assert!(matches!(result, Err(EngineError::Step(StepError::ModuleOff { .. }))));
    }
}
