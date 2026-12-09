//! Organising: sorting Downloads, the Desktop, screenshots and any folder you pick.
//! Feature list section 1.3. Built in phase 4.
//!
//! Only files directly in the folder are sorted; folders stay where they are. A file goes
//! to the first of the user's own rules whose words are in its name, then to the folder
//! for its type (Images, Documents and so on, made inside the folder being organised).
//! Anything else stays. Nothing is ever replaced: a name that's taken gets a number.

use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use handyman_module::{
    ActionInfo, Change, Guard, ItemOutcome, Module, ModuleInfo, PlanItem, SkippedItem, StepPlan, WorkContext, settings,
};
use handyman_ops::{free_name, in_use, move_error, move_file};
use handyman_safety::{expand_vars, is_partial_download, last_touched, real_path, same_path, still_being_written};
use handyman_tasks::{Recipe, Repeat, Schedule, Step, Trigger};
use handyman_win::KnownFolder;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::Deserialize;
use serde_json::json;

mod sort;

pub use sort::{KINDS, Kind, Rule, destination, is_month_folder, kind_of, month_folder, month_in_name, parse_rules};

const ACTIONS: &[ActionInfo] = &[
    ActionInfo::new("organiseDownloads", "Organise Downloads", Guard::Preview),
    ActionInfo::new("organiseDesktop", "Organise Desktop", Guard::Preview),
    ActionInfo::new("sortScreenshotsByMonth", "Sort screenshots by month", Guard::Preview),
    ActionInfo::new("organiseFolder", "Organise a folder you pick", Guard::Preview),
];

/// The folders new files are sorted into, by type.
pub const SORT_FOLDERS: &[&str] = &[
    "Images",
    "Documents",
    "Archives",
    "Installers",
    "Videos",
    "Audio",
    "Code",
];

/// Settings for sorting a folder by type and the user's own rules.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sorting {
    /// The folder to organise. Only for "Organise a folder you pick".
    #[serde(default)]
    pub folder: Option<String>,
    /// The user's own rules, one per line: `words = folder`. They come first.
    #[serde(default)]
    pub rules: Vec<String>,
    /// Which type folders to sort into, by id. Empty means all of them.
    #[serde(default)]
    pub kinds: Vec<String>,
}

/// Settings for sorting screenshots into month folders.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Months {
    /// Leave this month's screenshots where they are, so the newest are easy to find.
    #[serde(default = "yes")]
    pub leave_this_month: bool,
}

fn yes() -> bool {
    true
}

/// The folders organising works on, found once when Handyman starts.
#[derive(Debug, Clone, Default)]
pub struct Places {
    pub downloads: Option<PathBuf>,
    pub desktop: Option<PathBuf>,
    pub screenshots: Option<PathBuf>,
}

impl Places {
    /// This PC's folders, asked of Windows.
    pub fn this_pc() -> Self {
        Places {
            downloads: handyman_win::known_folder(KnownFolder::Downloads),
            desktop: handyman_win::known_folder(KnownFolder::Desktop),
            screenshots: handyman_win::known_folder(KnownFolder::Screenshots),
        }
    }
}

pub struct Organising {
    places: Places,
}

impl Organising {
    pub fn new() -> Self {
        Self::with(Places::this_pc())
    }

    /// Organising with given folders. For tests.
    pub fn with(places: Places) -> Self {
        Organising { places }
    }
}

impl Default for Organising {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for Organising {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "organising",
            name: "Organising",
            summary: "Sorts new files into folders by type, and can undo every move.",
            on_by_default: true,
            phase: 4,
        }
    }

    fn actions(&self) -> &'static [ActionInfo] {
        ACTIONS
    }

    fn ready_made(&self) -> Vec<Recipe> {
        let mut made = Vec::new();
        let watch = |folder: &PathBuf| Trigger::NewFile {
            folder: folder.display().to_string(),
        };
        if let Some(downloads) = &self.places.downloads {
            made.push(Recipe::ready_made(
                "organise-downloads",
                "Organise Downloads",
                watch(downloads),
                Step::new("organiseDownloads"),
            ));
        }
        if let Some(desktop) = &self.places.desktop {
            made.push(Recipe::ready_made(
                "organise-desktop",
                "Organise Desktop",
                watch(desktop),
                Step::new("organiseDesktop"),
            ));
        }
        // This month's screenshots stay put, so once a month is enough.
        made.push(Recipe::ready_made(
            "sort-screenshots-by-month",
            "Sort screenshots by month",
            Trigger::Schedule(Schedule {
                repeat: Repeat::Monthly,
                days: Vec::new(),
                time: "10:00".into(),
                catch_up: true,
            }),
            Step::with_settings("sortScreenshotsByMonth", json!({ "leaveThisMonth": true })),
        ));
        made
    }

    fn check_step(&self, step: &Step) -> Result<(), String> {
        if step.kind == "sortScreenshotsByMonth" {
            return settings::<Months>(step).map(|_| ());
        }
        let sorting: Sorting = settings(step)?;
        match (step.kind.as_str(), &sorting.folder) {
            ("organiseFolder", None) => return Err("Pick the folder to organise.".into()),
            ("organiseFolder", Some(folder)) if folder.trim().is_empty() => {
                return Err("Pick the folder to organise.".into());
            }
            ("organiseFolder", Some(folder)) if !expand_vars(folder).is_absolute() => {
                return Err(format!(
                    "\"{folder}\" needs to be a full folder path, such as D:\\Scans."
                ));
            }
            ("organiseFolder", _) => {}
            (_, Some(_)) => return Err("This one always organises the same folder, so it takes no folder.".into()),
            (_, None) => {}
        }
        if let Some(kind) = sorting
            .kinds
            .iter()
            .find(|id| !sort::kind_ids().any(|known| known == id.as_str()))
        {
            return Err(format!("Handyman doesn't sort \"{kind}\" files."));
        }
        parse_rules(&sorting.rules).map(|_| ())
    }

    fn plan(&self, step: &Step, cx: &WorkContext<'_>) -> Result<StepPlan, String> {
        match step.kind.as_str() {
            "sortScreenshotsByMonth" => self.plan_months(&settings(step)?, cx),
            kind => {
                let sorting: Sorting = settings(step)?;
                let (root, name) = match kind {
                    "organiseDownloads" => (self.places.downloads.clone(), "Downloads"),
                    "organiseDesktop" => (self.places.desktop.clone(), "Desktop"),
                    _ => (sorting.folder.as_deref().map(expand_vars), "picked"),
                };
                let root = root.ok_or_else(|| format!("Couldn't find your {name} folder."))?;
                plan_sorting(&root, &sorting, kind == "organiseDesktop", cx)
            }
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
            let outcome = match (&item.path, &item.to) {
                (Some(path), Some(to)) => move_item(item, path, to, cx),
                _ => ItemOutcome::Skipped("There was nothing to move.".into()),
            };
            report(index, outcome);
        }
        Ok(())
    }
}

impl Organising {
    /// Screenshots into month folders, such as `Screenshots\2026-12`, by the date in the
    /// name or, failing that, when the file last changed.
    fn plan_months(&self, months: &Months, cx: &WorkContext<'_>) -> Result<StepPlan, String> {
        let root = self
            .places
            .screenshots
            .as_ref()
            .ok_or("Couldn't find your Screenshots folder.")?;
        let root = real_path(root).map_err(|_| format!("Couldn't find {}.", root.display()))?;
        let zone = TimeZone::try_system().unwrap_or(TimeZone::UTC);
        let month_of = |when: Timestamp| {
            let date = when.to_zoned_datetime(zone.clone()).date();
            (date.year(), date.month())
        };
        let this_month = month_of(cx.now);

        let mut plan = StepPlan::default();
        for (path, name, meta) in files_in(&root, cx)? {
            if !sort::is_screenshot_file(&name) {
                continue;
            }
            let month = month_in_name(&name).or_else(|| {
                let changed = meta.modified().ok()?;
                Timestamp::try_from(changed).ok().map(month_of)
            });
            let Some(month) = month else { continue };
            if months.leave_this_month && month == this_month {
                continue;
            }
            let folder = month_folder(month);
            add_move(&mut plan, cx, path, &name, &meta, root.join(&folder), folder);
        }
        sort_plan(&mut plan);
        Ok(plan)
    }
}

/// Files directly in `root` sorted by type and the user's rules.
fn plan_sorting(root: &Path, sorting: &Sorting, desktop: bool, cx: &WorkContext<'_>) -> Result<StepPlan, String> {
    let root = real_path(root).map_err(|_| format!("Couldn't find {}.", root.display()))?;
    let rules = parse_rules(&sorting.rules)?;
    let mut plan = StepPlan::default();
    for (path, name, meta) in files_in(&root, cx)? {
        // Shortcuts on the Desktop are how the user starts things: they stay.
        if desktop && is_shortcut(&name) {
            continue;
        }
        // An unfinished download goes by its finished name, so the preview can say it waits.
        let finished = if is_partial_download(&path) {
            Path::new(&name)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or(&name)
        } else {
            &name
        };
        let Some((folder, group)) = destination(&root, finished, &rules, &sorting.kinds) else {
            continue;
        };
        if same_path(&folder, &root) {
            continue;
        }
        add_move(&mut plan, cx, path, &name, &meta, folder, group);
    }
    sort_plan(&mut plan);
    Ok(plan)
}

/// Plans one move, or says why the file stays.
fn add_move(
    plan: &mut StepPlan,
    cx: &WorkContext<'_>,
    path: PathBuf,
    name: &str,
    meta: &Metadata,
    folder: PathBuf,
    group: String,
) {
    let to = folder.join(name);
    let now = SystemTime::try_from(cx.now).unwrap_or_else(|_| SystemTime::now());
    let touched = last_touched(meta);
    let refused = cx
        .never_touch
        .check(&path)
        .and_then(|()| cx.never_touch.check(&to))
        .err()
        .or_else(|| {
            if is_partial_download(&path) {
                Some("Still downloading, so it stays.".into())
            } else if touched.is_none_or(|touched| still_being_written(touched, now)) {
                Some("Changed in the last 2 minutes, so it waits until it's finished.".into())
            } else {
                None
            }
        });
    match refused {
        Some(why) => plan.skipped.push(SkippedItem { path: Some(path), why }),
        None => {
            let mut item = PlanItem::path(Change::Move, path, group, meta.len());
            item.to = Some(free_name(&to));
            item.modified = touched.and_then(|touched| Timestamp::try_from(touched).ok());
            plan.items.push(item);
        }
    }
}

/// By where they go, then by name.
fn sort_plan(plan: &mut StepPlan) {
    plan.items.sort_by(|a, b| {
        a.group
            .to_lowercase()
            .cmp(&b.group.to_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
}

/// The files directly in a folder that are the user's own: not folders, links, hidden or
/// system files.
fn files_in(root: &Path, cx: &WorkContext<'_>) -> Result<Vec<(PathBuf, String, Metadata)>, String> {
    let entries = fs::read_dir(root).map_err(|err| format!("Couldn't read {}: {err}.", root.display()))?;
    let mut files = Vec::new();
    for entry in entries.flatten() {
        if cx.stop.is_stopped() {
            break;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let Some(name) = path.file_name().and_then(|name| name.to_str()).map(str::to_string) else {
            continue;
        };
        if !meta.is_file() || hidden(&name, &meta) {
            continue;
        }
        files.push((path, name, meta));
    }
    Ok(files)
}

/// Hidden and system files, such as `desktop.ini`, are Windows' or an app's, not the user's.
fn hidden(name: &str, meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const HIDDEN: u32 = 0x2;
        const SYSTEM: u32 = 0x4;
        if meta.file_attributes() & (HIDDEN | SYSTEM) != 0 {
            return true;
        }
    }
    #[cfg(not(windows))]
    let _ = meta;
    name.starts_with('.') || name.eq_ignore_ascii_case("desktop.ini") || name.eq_ignore_ascii_case("thumbs.db")
}

fn is_shortcut(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk") || ext.eq_ignore_ascii_case("url"))
}

/// Moves one planned file, checking it again first. A name taken since the plan gets the
/// next free number.
fn move_item(item: &PlanItem, path: &Path, to: &Path, cx: &WorkContext<'_>) -> ItemOutcome {
    if let Err(why) = cx.never_touch.check(path).and_then(|()| cx.never_touch.check(to)) {
        return ItemOutcome::Skipped(why);
    }
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(_) => return ItemOutcome::Skipped("It was already gone.".into()),
    };
    if !meta.is_file() {
        return ItemOutcome::Skipped("It's no longer a file, so it stayed.".into());
    }
    let planned = item.modified.and_then(|when| SystemTime::try_from(when).ok());
    if let (Some(planned), Some(touched)) = (planned, last_touched(&meta))
        && touched > planned
    {
        return ItemOutcome::Skipped("It changed after the preview, so it stayed.".into());
    }
    // The plan's name may have a number already; start again from the file's own name.
    let wanted = match (to.parent(), path.file_name()) {
        (Some(folder), Some(name)) => folder.join(name),
        _ => to.to_path_buf(),
    };
    match move_file(path, &wanted) {
        Ok(to) => ItemOutcome::Moved { to },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => ItemOutcome::Skipped("It was already gone.".into()),
        Err(err) if in_use(&err) || err.kind() == std::io::ErrorKind::PermissionDenied => {
            ItemOutcome::Skipped(move_error(&err, path))
        }
        Err(err) => ItemOutcome::Failed(move_error(&err, path)),
    }
}

#[cfg(test)]
mod tests;
