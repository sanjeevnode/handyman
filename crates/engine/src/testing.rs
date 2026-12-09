//! A fake module and machine for the engine's tests.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use handyman_module::{
    ActionInfo, Change, Guard, ItemOutcome, LeadIn, Module, ModuleInfo, PlanItem, Registry, StepPlan, WorkContext,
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
    /// Each byte counts as this many, so tests can pretend files are huge.
    #[serde(default)]
    scale: Option<u64>,
    /// Wait for a look every time, as a step that costs the user work afterwards does.
    #[serde(default)]
    ask_first: bool,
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
    fn ready_made(&self) -> Vec<Recipe> {
        vec![
            Recipe::ready_made(
                "clear-junk",
                "Clear junk",
                Trigger::Startup,
                Step::with_settings("deleteFiles", serde_json::json!({ "folder": "C:\\Junk" })),
            ),
            // Needs a folder from the user before it can run.
            Recipe::ready_made(
                "clear-somewhere",
                "Clear somewhere",
                Trigger::Button,
                Step::new("deleteFiles"),
            ),
        ]
    }
    fn check_step(&self, step: &Step) -> Result<(), String> {
        settings::<Folder>(step).map(|_| ())
    }
    fn plan(&self, step: &Step, cx: &WorkContext<'_>) -> Result<StepPlan, String> {
        let Folder {
            folder,
            scale,
            ask_first,
        } = settings::<Folder>(step)?;
        let mut skipped = Vec::new();
        let mut items: Vec<PlanItem> = std::fs::read_dir(&folder)
            .map_err(|error| error.to_string())?
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| {
                let bytes = entry.metadata().ok()?.len() * scale.unwrap_or(1);
                if let Err(why) = cx.never_touch.check(&entry.path()) {
                    skipped.push(handyman_module::SkippedItem {
                        path: Some(entry.path()),
                        why,
                    });
                    return None;
                }
                Some(PlanItem::path(Change::DeleteForever, entry.path(), "files", bytes))
            })
            .collect();
        items.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(StepPlan {
            items,
            skipped,
            warning: ask_first.then(|| "Every project needs setting up again afterwards.".into()),
            ask_first,
        })
    }
    fn act(
        &self,
        _step: &Step,
        items: &[PlanItem],
        cx: &WorkContext<'_>,
        report: &mut dyn FnMut(usize, ItemOutcome),
    ) -> Result<(), String> {
        for (index, item) in items.iter().enumerate() {
            if cx.stop.is_stopped() {
                break;
            }
            let path = item.path.as_ref().expect("file items have paths");
            match std::fs::remove_file(path) {
                Ok(()) => report(index, ItemOutcome::Done { freed: item.bytes }),
                Err(error) => report(index, ItemOutcome::Failed(error.to_string())),
            }
            if STOP_AFTER_ONE.with(Cell::get) {
                cx.stop.stop();
            }
        }
        Ok(())
    }
}

/// A pretend shut down: one item, nothing happens. With `"clearFirst": folder`, it
/// deletes the files in that folder first, as a lead-in that may fail.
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
        const ACTIONS: &[ActionInfo] = &[
            ActionInfo::new("fakeShutDown", "Shut down", Guard::Confirm),
            ActionInfo::new("fakeRestart", "Restart", Guard::Confirm),
            ActionInfo::new("fakeRun", "Run a command", Guard::None).runs_code(),
        ];
        ACTIONS
    }
    fn check_step(&self, _step: &Step) -> Result<(), String> {
        Ok(())
    }
    fn lead_ins(&self, step: &Step) -> Vec<LeadIn> {
        step.params
            .get("clearFirst")
            .map(|folder| LeadIn {
                step: Step::with_settings("deleteFiles", serde_json::json!({ "folder": folder })),
                must_finish: false,
            })
            .into_iter()
            .collect()
    }
    fn plan(&self, _step: &Step, _cx: &WorkContext<'_>) -> Result<StepPlan, String> {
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
            ..StepPlan::default()
        })
    }
    fn act(
        &self,
        _: &Step,
        _: &[PlanItem],
        _: &WorkContext<'_>,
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
        builtin: None,
    }
}

/// A pretend shut down that clears a folder first.
pub fn shut_down_recipe(clear_first: &str) -> Recipe {
    Recipe {
        format: 1,
        name: "Shut down".into(),
        enabled: true,
        when: vec![Trigger::Button],
        conditions: vec![],
        steps: vec![Step::with_settings(
            "fakeShutDown",
            serde_json::json!({ "clearFirst": clear_first }),
        )],
        builtin: None,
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
