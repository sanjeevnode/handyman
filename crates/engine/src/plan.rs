//! A task's plan: what each step would change. Making one changes nothing.

use std::path::PathBuf;

use handyman_module::{Guard, NeverTouch, Registry, SkippedItem, StepError, StepPlan, StopFlag, WorkContext};
use handyman_store::Timestamp;
use handyman_tasks::{Recipe, Step};
use serde::Serialize;

use crate::{EngineError, Result};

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

impl TaskPlan {
    pub fn item_count(&self) -> usize {
        self.steps.iter().map(|step| step.plan.items.len()).sum()
    }

    pub fn total_bytes(&self) -> u64 {
        self.steps.iter().map(|step| step.plan.total_bytes()).sum()
    }

    /// It deletes or moves something, so the user sees it first.
    pub fn needs_preview(&self) -> bool {
        self.steps
            .iter()
            .any(|step| step.guard == Guard::Preview && !step.plan.items.is_empty())
    }

    /// It ends the user's work (shut down, close everything), so it needs a yes first.
    pub fn needs_confirm(&self) -> bool {
        self.steps
            .iter()
            .any(|step| step.guard == Guard::Confirm && !step.plan.items.is_empty())
    }

    /// Leaves out the items at these paths, the ones the user unticked in the preview.
    /// They are listed as skipped instead, so the activity log says why they stayed.
    pub fn keep(&mut self, paths: &[PathBuf]) {
        for step in &mut self.steps {
            let (kept, rest) = std::mem::take(&mut step.plan.items)
                .into_iter()
                .partition(|item| item.path.as_ref().is_some_and(|path| paths.contains(path)));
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
pub fn plan_recipe(
    registry: &Registry,
    task_id: Option<i64>,
    recipe: &Recipe,
    is_on: impl Fn(&str) -> bool,
    stop: &StopFlag,
    never_touch: &NeverTouch,
    now: Timestamp,
) -> Result<TaskPlan> {
    registry.check_recipe(recipe, &is_on)?;
    let cx = WorkContext {
        stop,
        conditions: &recipe.conditions,
        never_touch,
        now,
    };
    let mut steps = Vec::with_capacity(recipe.steps.len());
    for step in &recipe.steps {
        let unknown = || StepError::Unknown(step.kind.clone());
        let module = registry.owner_of(&step.kind).ok_or_else(unknown)?;
        let action = registry.action(&step.kind).ok_or_else(unknown)?;
        let plan = module.plan(step, &cx).map_err(EngineError::Plan)?;
        if stop.is_stopped() {
            return Err(EngineError::Stopped);
        }
        steps.push(PlannedStep {
            step: step.clone(),
            name: action.name.to_string(),
            guard: action.guard,
            plan,
        });
    }
    Ok(TaskPlan {
        task_id,
        task_name: recipe.name.clone(),
        made_at: now,
        steps,
        warning: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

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
            now(),
        )
        .unwrap();
        assert_eq!((plan.item_count(), plan.total_bytes()), (2, 30));
        assert!(plan.needs_preview());
        assert!(!plan.needs_confirm());
        assert!(files.iter().all(|file| file.exists()));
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
            now(),
        )
        .unwrap();
        plan.keep(&[files[1].clone()]);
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
            now(),
        );
        assert!(matches!(result, Err(EngineError::Step(StepError::ModuleOff { .. }))));
    }
}
