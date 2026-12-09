//! Developer cleaning: project build folders, Gradle and package manager caches.
//! Feature list section 1.2; how it works is in the task library, section 2.
//!
//! Build folders are deleted for good: the project's own tools make them again
//! (`npm install`, `cargo build` and so on), and the Recycle Bin would free no space.
//! Only projects nobody has changed for a while are cleaned, 14 days unless the task
//! says otherwise.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use handyman_module::{
    ActionInfo, Change, Guard, ItemOutcome, Module, ModuleInfo, PlanItem, SkippedItem, StepPlan, WorkContext, settings,
};
use handyman_ops::delete_forever;
use handyman_safety::{cloud_folder, expand_vars, real_path};
use handyman_tasks::{Condition, Recipe, Schedule, Step, Trigger, Weekday};
use jiff::{SignedDuration, Timestamp};
use serde::Deserialize;
use serde_json::json;

mod projects;

pub use projects::{BuildFolder, KINDS, Kind, MAX_DEPTH, Project, Wanted, code_folders, drives, find_projects};

const ACTIONS: &[ActionInfo] = &[
    ActionInfo::new("cleanProjectFolders", "Clean project build folders", Guard::Preview),
    ActionInfo::new("gradleCleanup", "Gradle cleanup", Guard::Preview).later(),
    ActionInfo::new("clearPackageCaches", "Clear package manager caches", Guard::Preview).later(),
];

/// Project types Handyman recognises, from the task library.
pub const PROJECT_TYPES: &[&str] = &["node", "flutter", "android", "rust", "python", "dotnet", "maven"];

/// Package managers whose caches it can clear, each with its own switch.
pub const PACKAGE_TOOLS: &[&str] = &["npm", "pnpm", "yarn", "pip", "dart", "cargo", "nuget"];

/// How long a project must be left alone before its build folders go, unless the task
/// says otherwise with "Only projects I haven't changed for".
pub const DEFAULT_DAYS: u32 = 14;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectFolders {
    /// Where your code lives, such as "D:\\Projects".
    pub roots: Vec<String>,
    /// Which kinds of project. Empty means all of them.
    #[serde(default)]
    pub project_types: Vec<String>,
    /// Also `dist` and `build` in Node projects. Some projects keep files there.
    #[serde(default)]
    pub also_output: bool,
    /// Also `.venv` and `venv` in Python projects, which are slow to make again.
    #[serde(default)]
    pub also_venvs: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageCaches {
    pub tools: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoSettings {}

fn unknown<'a>(given: &'a [String], known: &[&str]) -> Option<&'a String> {
    given.iter().find(|item| !known.contains(&item.as_str()))
}

/// Where code lives on this PC, and which folders are in OneDrive.
#[derive(Debug, Clone, Default)]
pub struct Places {
    /// Folders where code usually lives that are on this PC, for the ready-made task.
    pub code_folders: Vec<PathBuf>,
    pub cloud_roots: Vec<PathBuf>,
}

impl Places {
    pub fn this_pc() -> Self {
        let profile = std::env::var_os("USERPROFILE").map(PathBuf::from);
        Places {
            code_folders: code_folders(profile.as_deref(), &drives()),
            cloud_roots: handyman_safety::cloud_roots(),
        }
    }
}

pub struct DevCleaning {
    places: Places,
}

impl DevCleaning {
    pub fn new() -> Self {
        Self::with(Places::this_pc())
    }

    /// Developer cleaning with given folders. For tests.
    pub fn with(places: Places) -> Self {
        DevCleaning { places }
    }
}

impl Default for DevCleaning {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for DevCleaning {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "dev-cleaning",
            name: "Developer cleaning",
            summary: "Deletes build folders in projects you haven't touched for a while, and clears developer caches.",
            on_by_default: true,
            phase: 3,
        }
    }

    fn actions(&self) -> &'static [ActionInfo] {
        ACTIONS
    }

    fn ready_made(&self) -> Vec<Recipe> {
        let roots: Vec<String> = self
            .places
            .code_folders
            .iter()
            .map(|folder| folder.display().to_string())
            .collect();
        let mut recipe = Recipe::ready_made(
            "clean-project-folders",
            "Clean project build folders",
            Trigger::Schedule(Schedule::weekly(Weekday::Sun, "21:00")),
            Step::with_settings("cleanProjectFolders", json!({ "roots": roots })),
        );
        recipe.conditions = vec![
            Condition::ProjectNotChangedFor { days: DEFAULT_DAYS },
            Condition::PluggedIn,
        ];
        vec![recipe]
    }

    fn check_step(&self, step: &Step) -> Result<(), String> {
        match step.kind.as_str() {
            "cleanProjectFolders" => {
                let folders: ProjectFolders = settings(step)?;
                if folders.roots.iter().all(|root| root.trim().is_empty()) {
                    return Err("Pick at least one folder where your projects are.".into());
                }
                if let Some(root) = folders.roots.iter().find(|root| !expand_vars(root).is_absolute()) {
                    return Err(format!(
                        "\"{root}\" needs to be a full folder path, such as D:\\Projects."
                    ));
                }
                match unknown(&folders.project_types, PROJECT_TYPES) {
                    Some(kind) => Err(format!("Handyman doesn't know \"{kind}\" projects.")),
                    None => Ok(()),
                }
            }
            "clearPackageCaches" => {
                let caches: PackageCaches = settings(step)?;
                if caches.tools.is_empty() {
                    return Err("Turn on at least one package manager.".into());
                }
                match unknown(&caches.tools, PACKAGE_TOOLS) {
                    Some(tool) => Err(format!("Handyman can't clear the cache of \"{tool}\".")),
                    None => Ok(()),
                }
            }
            _ => settings::<NoSettings>(step).map(|_| ()),
        }
    }

    fn suggestions(&self, kind: &str, setting: &str) -> Vec<String> {
        match (kind, setting) {
            ("cleanProjectFolders", "roots") => self
                .places
                .code_folders
                .iter()
                .map(|folder| folder.display().to_string())
                .collect(),
            _ => Vec::new(),
        }
    }

    fn plan(&self, step: &Step, cx: &WorkContext<'_>) -> Result<StepPlan, String> {
        match step.kind.as_str() {
            "cleanProjectFolders" => self.plan_projects(&settings(step)?, cx),
            _ => Err(format!(
                "\"{}\" isn't built yet. It comes in a later version of Handyman.",
                ACTIONS
                    .iter()
                    .find(|action| action.kind == step.kind)
                    .map_or(step.kind.as_str(), |action| action.name)
            )),
        }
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
                return Ok(());
            }
            let Some(path) = &item.path else {
                report(index, ItemOutcome::Skipped("Nothing to do.".into()));
                continue;
            };
            if let Err(why) = cx.never_touch.check(path) {
                report(index, ItemOutcome::Skipped(why));
                continue;
            }
            report_each(index, delete_build_folder(item, path, cx), report);
        }
        Ok(())
    }
}

impl DevCleaning {
    fn plan_projects(&self, folders: &ProjectFolders, cx: &WorkContext<'_>) -> Result<StepPlan, String> {
        let wanted = Wanted {
            kinds: folders
                .project_types
                .iter()
                .filter_map(|id| projects::kind(id))
                .collect(),
            also_output: folders.also_output,
            also_venvs: folders.also_venvs,
        };
        let days = cx
            .conditions
            .iter()
            .find_map(|condition| match condition {
                Condition::ProjectNotChangedFor { days } => Some(*days),
                _ => None,
            })
            .unwrap_or(DEFAULT_DAYS);
        let cutoff = system_time(
            cx.now
                .checked_sub(SignedDuration::from_hours(i64::from(days) * 24))
                .unwrap_or(Timestamp::MIN),
        );
        let stop = || cx.stop.is_stopped();

        let mut plan = StepPlan::default();
        let mut seen: Vec<PathBuf> = Vec::new();
        for root in folders.roots.iter().filter(|root| !root.trim().is_empty()) {
            let given = expand_vars(root);
            let Ok(root) = real_path(&given) else {
                plan.skipped.push(skipped(given, "This folder isn't there."));
                continue;
            };
            // A folder inside another one already scanned is scanned once.
            if seen.iter().any(|known| root.starts_with(known)) {
                continue;
            }
            seen.retain(|known| !known.starts_with(&root));
            seen.push(root.clone());
            // The root itself is never deleted, so it isn't checked against never-touch:
            // a listed folder inside it only keeps that folder. Each build folder is checked.
            if plan.warning.is_none() && cloud_folder(&root, &self.places.cloud_roots).is_some() {
                plan.warning = Some(format!(
                    "{} is in OneDrive. Build folders deleted there are deleted from OneDrive on your other devices too.",
                    root.display()
                ));
            }
            for project in find_projects(&root, &wanted, &stop) {
                plan_project(&mut plan, project, cutoff, cx);
            }
        }
        plan.items
            .sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
        Ok(plan)
    }
}

/// Adds a project's build folders to the plan, or says why they stay.
fn plan_project(plan: &mut StepPlan, project: Project, cutoff: SystemTime, cx: &WorkContext<'_>) {
    let stop = || cx.stop.is_stopped();
    if let Some(changed) = project.last_changed
        && changed > cutoff
    {
        plan.skipped.push(skipped(
            project.folder,
            format!("Changed {}, so its build folders stay.", ago(changed, cx.now)),
        ));
        return;
    }
    let last_changed = project.last_changed.and_then(|when| Timestamp::try_from(when).ok());
    for folder in project.build_folders {
        if let Err(why) = cx.never_touch.check(&folder.path) {
            plan.skipped.push(skipped(folder.path, why));
            continue;
        }
        let found = handyman_scan::measure(&folder.path, &stop);
        if found.placeholders > 0 {
            plan.skipped
                .push(skipped(folder.path, "Holds OneDrive files that aren't on this PC."));
            continue;
        }
        if found.files == 0 && found.links == 0 {
            continue;
        }
        let mut item = PlanItem::path(Change::DeleteForever, folder.path, folder.name, found.bytes);
        item.modified = last_changed;
        item.detail = Some(folder.restore.into());
        plan.items.push(item);
    }
}

/// How deleting one build folder went: possibly part freed and part left.
fn delete_build_folder(item: &PlanItem, path: &Path, cx: &WorkContext<'_>) -> Vec<ItemOutcome> {
    match fs::symlink_metadata(path) {
        Err(_) => return vec![ItemOutcome::Skipped("It was already gone.".into())],
        Ok(meta) if !meta.is_dir() => {
            return vec![ItemOutcome::Skipped("It's no longer a folder, so it was left.".into())];
        }
        Ok(_) => {}
    }
    // Someone went back to the project since the plan: leave it.
    let planned = item.modified.and_then(|when| SystemTime::try_from(when).ok());
    if let (Some(planned), Some(project)) = (planned, projects::project_of(path))
        && projects::recent_activity(project).is_some_and(|touched| touched > planned)
    {
        return vec![ItemOutcome::Skipped(
            "The project changed after the preview, so it was left.".into(),
        )];
    }
    // Windows won't rename a folder while a program has a file in it open, so a rename
    // first finds a build folder in use before any of it is deleted. If anything inside
    // stays after all, it gets its name back.
    let parked = parked_name(path);
    if let Err(error) = fs::rename(path, &parked) {
        return vec![ItemOutcome::Skipped(in_use(&error))];
    }
    let removal = delete_forever(&parked, None, &|| cx.stop.is_stopped());
    if removal.complete() {
        return vec![ItemOutcome::Done { freed: removal.freed }];
    }
    let _ = fs::rename(&parked, path);
    let mut outcomes = Vec::new();
    if removal.freed > 0 {
        outcomes.push(ItemOutcome::Done { freed: removal.freed });
    }
    let why = removal
        .why_left
        .unwrap_or_else(|| "Stopped before it was finished.".into());
    outcomes.push(ItemOutcome::Skipped(match removal.left {
        0 | 1 => why,
        left => format!("{left} things inside were left. {why}"),
    }));
    outcomes
}

/// A free name next to the folder, such as `node_modules.handyman-1`, to delete it under.
fn parked_name(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    (1..)
        .map(|n| path.with_file_name(format!("{name}.handyman-{n}")))
        .find(|parked| fs::symlink_metadata(parked).is_err())
        .expect("some number is free")
}

/// Why a build folder couldn't be set aside to delete, in plain words.
fn in_use(error: &std::io::Error) -> String {
    // 5 is "access denied" and 32 "in use by another process", which Windows gives when
    // a program has a file in the folder open.
    if error.kind() == std::io::ErrorKind::PermissionDenied || error.raw_os_error() == Some(32) {
        "A program has something in it open, so it was left. It goes next time.".into()
    } else {
        format!("It couldn't be removed: {error}.")
    }
}

fn report_each(index: usize, outcomes: Vec<ItemOutcome>, report: &mut dyn FnMut(usize, ItemOutcome)) {
    for outcome in outcomes {
        report(index, outcome);
    }
}

/// "today", "yesterday" or "5 days ago".
fn ago(when: SystemTime, now: Timestamp) -> String {
    let now = system_time(now);
    let days = now.duration_since(when).map_or(0, |gap| gap.as_secs() / 86_400);
    match days {
        0 => "today".into(),
        1 => "yesterday".into(),
        days => format!("{days} days ago"),
    }
}

/// A time out of range becomes 1970, which makes nothing old enough to clear.
fn system_time(when: Timestamp) -> SystemTime {
    SystemTime::try_from(when).unwrap_or(SystemTime::UNIX_EPOCH)
}

fn skipped(path: impl Into<PathBuf>, why: impl Into<String>) -> SkippedItem {
    SkippedItem {
        path: Some(path.into()),
        why: why.into(),
    }
}

#[cfg(test)]
mod tests;
