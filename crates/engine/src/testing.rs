//! A fake module and machine for the engine's tests.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use handyman_module::{
    ActionInfo, Change, Guard, ItemOutcome, Module, ModuleInfo, PlanContext, PlanItem, Registry, StepPlan, StopFlag,
    settings,
};
use handyman_store::{Store, Timestamp};
use handyman_tasks::{Recipe, Step, Trigger};

use crate::Machine;

thread_local! {
    /// Makes the fake module press Stop after its first file.
    pub static STOP_AFTER_ONE: Cell<bool> = const { Cell::new(false) };
}

pub struct FakeMachine {
    pub plugged_in: Option<bool>,
    pub idle_minutes: Option<u32>,
    pub free_gb: Option<u64>,
}

impl FakeMachine {
    pub fn plugged_in() -> Self {
        FakeMachine {
            plugged_in: Some(true),
            idle_minutes: Some(60),
            free_gb: Some(100),
        }
    }
}

impl Machine for FakeMachine {
    fn plugged_in(&self) -> Option<bool> {
        self.plugged_in
    }
    fn idle_minutes(&self) -> Option<u32> {
        self.idle_minutes
    }
    fn free_bytes(&self, _drive: &str) -> Option<u64> {
        self.free_gb.map(|gb| gb * 1024 * 1024 * 1024)
    }
}

/// Deletes the files directly in a folder.
struct Files;

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Folder {
    folder: PathBuf,
}

impl Module for Files {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "files",
            name: "Files",
            summary: "For tests.",
            on_by_default: true,
            phase: 0,
        }
    }
    fn actions(&self) -> &'static [ActionInfo] {
        const ACTIONS: &[ActionInfo] = &[ActionInfo::new("deleteFiles", "Delete files", Guard::Preview)];
        ACTIONS
    }
    fn check_step(&self, step: &Step) -> Result<(), String> {
        settings::<Folder>(step).map(|_| ())
    }
    fn plan(&self, step: &Step, _cx: &PlanContext<'_>) -> Result<StepPlan, String> {
        let folder = settings::<Folder>(step)?.folder;
        let mut items: Vec<PlanItem> = std::fs::read_dir(&folder)
            .map_err(|error| error.to_string())?
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| {
                let bytes = entry.metadata().ok()?.len();
                Some(PlanItem::path(Change::DeleteForever, entry.path(), "files", bytes))
            })
            .collect();
        items.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(StepPlan { items, skipped: vec![] })
    }
    fn act(
        &self,
        _step: &Step,
        items: &[PlanItem],
        stop: &StopFlag,
        report: &mut dyn FnMut(usize, ItemOutcome),
    ) -> Result<(), String> {
        for (index, item) in items.iter().enumerate() {
            if stop.is_stopped() {
                break;
            }
            let path = item.path.as_ref().expect("file items have paths");
            match std::fs::remove_file(path) {
                Ok(()) => report(index, ItemOutcome::Done { freed: item.bytes }),
                Err(error) => report(index, ItemOutcome::Failed(error.to_string())),
            }
            if STOP_AFTER_ONE.with(Cell::get) {
                stop.stop();
            }
        }
        Ok(())
    }
}

/// A pretend shut down: one item, nothing happens.
struct Power;

impl Module for Power {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "power",
            name: "Power",
            summary: "For tests.",
            on_by_default: true,
            phase: 0,
        }
    }
    fn actions(&self) -> &'static [ActionInfo] {
        const ACTIONS: &[ActionInfo] = &[ActionInfo::new("fakeShutDown", "Shut down", Guard::Confirm)];
        ACTIONS
    }
    fn check_step(&self, _step: &Step) -> Result<(), String> {
        Ok(())
    }
    fn plan(&self, _step: &Step, _cx: &PlanContext<'_>) -> Result<StepPlan, String> {
        let item = PlanItem {
            change: Change::Power,
            path: None,
            to: None,
            group: "PC".into(),
            bytes: 0,
            modified: None,
            detail: None,
        };
        Ok(StepPlan {
            items: vec![item],
            skipped: vec![],
        })
    }
    fn act(
        &self,
        _: &Step,
        _: &[PlanItem],
        _: &StopFlag,
        report: &mut dyn FnMut(usize, ItemOutcome),
    ) -> Result<(), String> {
        report(0, ItemOutcome::Done { freed: 0 });
        Ok(())
    }
}

pub fn setup() -> (Mutex<Store>, Registry, tempfile::TempDir) {
    let store = Store::open_in_memory().unwrap();
    let registry = Registry::new(vec![Box::new(Files), Box::new(Power)]).unwrap();
    (Mutex::new(store), registry, tempfile::tempdir().unwrap())
}

pub fn now() -> Timestamp {
    "2026-12-09T09:00:00Z".parse().unwrap()
}

pub fn delete_files_recipe(folder: &str) -> Recipe {
    let mut step = Step::new("deleteFiles");
    step.params.insert("folder".into(), folder.into());
    Recipe {
        format: 1,
        name: "Delete files".into(),
        enabled: true,
        when: vec![Trigger::Button],
        conditions: vec![],
        steps: vec![step],
    }
}

pub fn make_files(dir: &Path, files: &[(&str, usize)]) -> Vec<PathBuf> {
    files
        .iter()
        .map(|(name, size)| {
            let path = dir.join(name);
            std::fs::write(&path, vec![b'x'; *size]).unwrap();
            path
        })
        .collect()
}
