//! Cleaning: Temp folders, the Recycle Bin, old screenshots and old Downloads.
//! Feature list section 1.1; how each task works is in the task library, section 1.
//!
//! - Temp files are deleted for good: the computer makes them again, and the Recycle Bin
//!   would free no space.
//! - Screenshots and Downloads are the user's own files, so they go to the Recycle Bin,
//!   unless the user chose in Settings to delete them for good.
//! - Emptying the Recycle Bin only removes things deleted more than N days ago.
//! - Windows Temp needs an administrator: see [`windows_temp`].

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use handyman_module::{
    ActionInfo, Change, Guard, ItemOutcome, Module, ModuleInfo, PlanItem, SkippedItem, StepPlan, WorkContext, settings,
};
use handyman_ops::{BinItem, RecycleBin, SystemRecycleBin, delete_forever};
use handyman_safety::{
    cloud_folder, expand_vars as expand, is_cloud_placeholder, is_partial_download, last_touched, real_path,
};
use handyman_tasks::{Recipe, Schedule, Step, Trigger, Weekday};
use handyman_win::KnownFolder;
use jiff::{SignedDuration, Timestamp};
use serde::Deserialize;
use serde_json::json;

mod screenshots;
mod windows_temp;

pub use screenshots::{looks_like_a_capture, looks_like_a_screenshot};
pub use windows_temp::{ADMIN_JOB, AsAdminFn, admin_job, windows_temp};

/// The longest "older than" a step can ask for: a hundred years.
const MAX_DAYS: u32 = 36_500;

const ACTIONS: &[ActionInfo] = &[
    ActionInfo::new("clearTemp", "Clear Temp folder", Guard::Preview),
    ActionInfo::new("clearWindowsTemp", "Clear Windows Temp folder", Guard::Preview).admin(),
    ActionInfo::new("emptyRecycleBin", "Empty Recycle Bin", Guard::Preview),
    ActionInfo::new("clearOldScreenshots", "Clear old screenshots", Guard::Preview),
    ActionInfo::new("clearOldDownloads", "Clear old Downloads", Guard::Preview),
];

/// Settings shared by the "older than N days" actions.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OlderThan {
    pub older_than_days: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OldScreenshots {
    pub older_than_days: Option<u32>,
    /// More folders to clear, such as ShareX's, besides `Pictures\Screenshots`.
    #[serde(default)]
    pub folders: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OldDownloads {
    pub older_than_days: Option<u32>,
    /// Which kinds of file, from [`DOWNLOAD_TYPES`]. Required: Handyman never guesses.
    pub types: Vec<String>,
}

/// A kind of file "Clear old Downloads" can clear: its id, its name, and its file endings.
pub type DownloadType = (&'static str, &'static str, &'static [&'static str]);

/// The kinds of file "Clear old Downloads" can clear.
pub const DOWNLOAD_TYPES: &[DownloadType] = &[
    (
        "installers",
        "Installers",
        &["exe", "msi", "msix", "msixbundle", "appx", "appxbundle"],
    ),
    (
        "archives",
        "Archives",
        &["zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "zst"],
    ),
    ("diskImages", "Disk images", &["iso", "img", "vhd", "vhdx", "dmg"]),
    ("torrents", "Torrents", &["torrent"]),
];

/// The defaults from the task library.
pub fn default_days(kind: &str) -> u32 {
    match kind {
        "clearTemp" => 2,
        "clearWindowsTemp" => 7,
        _ => 30,
    }
}

/// Where the folders this module cleans are on this PC.
#[derive(Debug, Clone, Default)]
pub struct Places {
    /// The user's Temp folder, `%TEMP%`.
    pub temp: Option<PathBuf>,
    /// `C:\Windows\Temp`. None off Windows.
    pub windows_temp: Option<PathBuf>,
    /// `Pictures\Screenshots`, wherever Windows has it.
    pub screenshots: Option<PathBuf>,
    pub downloads: Option<PathBuf>,
    /// OneDrive folders. Deleting there deletes in the cloud too, so the preview says so.
    pub cloud_roots: Vec<PathBuf>,
}

impl Places {
    /// This PC's folders, asked of Windows.
    pub fn this_pc() -> Self {
        Places {
            temp: Some(std::env::temp_dir()),
            windows_temp: windows_temp(),
            screenshots: handyman_win::known_folder(KnownFolder::Screenshots),
            downloads: handyman_win::known_folder(KnownFolder::Downloads),
            cloud_roots: handyman_safety::cloud_roots(),
        }
    }
}

pub struct Cleaning {
    places: Places,
    bin: Box<dyn RecycleBin>,
    as_admin: AsAdminFn,
}

impl Cleaning {
    /// Cleaning for this PC, with the real Recycle Bin.
    pub fn new() -> Self {
        Self::with(Places::this_pc(), Box::new(SystemRecycleBin))
    }

    /// Cleaning with given folders and Recycle Bin. For tests.
    pub fn with(places: Places, bin: Box<dyn RecycleBin>) -> Self {
        Cleaning {
            places,
            bin,
            as_admin: handyman_win::run_as_admin,
        }
    }

    /// Starts programs as administrator with `as_admin`. For tests.
    pub fn with_as_admin(mut self, as_admin: AsAdminFn) -> Self {
        self.as_admin = as_admin;
        self
    }
}

impl Default for Cleaning {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for Cleaning {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "cleaning",
            name: "Cleaning",
            summary: "Clears Temp folders, old screenshots and old Downloads, and empties the Recycle Bin.",
            on_by_default: true,
            phase: 2,
        }
    }

    fn actions(&self) -> &'static [ActionInfo] {
        ACTIONS
    }

    fn ready_made(&self) -> Vec<Recipe> {
        let sunday_evening = || Trigger::Schedule(Schedule::weekly(Weekday::Sun, "20:00"));
        vec![
            Recipe::ready_made(
                "clear-temp",
                "Clear Temp folder",
                Trigger::Startup,
                Step::with_settings("clearTemp", json!({ "olderThanDays": 2 })),
            ),
            Recipe::ready_made(
                "empty-recycle-bin",
                "Empty Recycle Bin",
                sunday_evening(),
                Step::with_settings("emptyRecycleBin", json!({ "olderThanDays": 30 })),
            ),
            Recipe::ready_made(
                "clear-old-screenshots",
                "Clear old screenshots",
                sunday_evening(),
                Step::with_settings("clearOldScreenshots", json!({ "olderThanDays": 30 })),
            ),
            Recipe::ready_made(
                "clear-old-downloads",
                "Clear old Downloads",
                sunday_evening(),
                Step::with_settings(
                    "clearOldDownloads",
                    json!({ "olderThanDays": 30, "types": ["installers", "archives"] }),
                ),
            ),
        ]
    }

    fn check_step(&self, step: &Step) -> Result<(), String> {
        let days = match step.kind.as_str() {
            "clearOldDownloads" => {
                let downloads: OldDownloads = settings(step)?;
                if downloads.types.is_empty() {
                    return Err("Pick at least one kind of file to clear from Downloads.".into());
                }
                if let Some(unknown) = downloads.types.iter().find(|kind| download_type(kind).is_none()) {
                    return Err(format!("\"{unknown}\" isn't a kind of file Handyman knows."));
                }
                downloads.older_than_days
            }
            "clearOldScreenshots" => {
                let screenshots: OldScreenshots = settings(step)?;
                for folder in &screenshots.folders {
                    if !expand(folder).is_absolute() {
                        return Err(format!(
                            "\"{folder}\" needs to be a full folder path, such as D:\\ShareX\\Screenshots."
                        ));
                    }
                }
                screenshots.older_than_days
            }
            _ => settings::<OlderThan>(step)?.older_than_days,
        };
        match days {
            Some(0) => Err("\"Older than\" needs to be at least 1 day.".into()),
            Some(days) if days > MAX_DAYS => Err(format!("\"Older than\" can be at most {MAX_DAYS} days.")),
            _ => Ok(()),
        }
    }

    fn plan(&self, step: &Step, cx: &WorkContext<'_>) -> Result<StepPlan, String> {
        match step.kind.as_str() {
            "clearTemp" => {
                let days = settings::<OlderThan>(step)?.older_than_days;
                self.plan_temp(cx, days.unwrap_or(default_days(&step.kind)))
            }
            "clearWindowsTemp" => {
                let days = settings::<OlderThan>(step)?.older_than_days;
                self.plan_windows_temp(cx, days.unwrap_or(default_days(&step.kind)))
            }
            "emptyRecycleBin" => self.plan_recycle_bin(cx, settings::<OlderThan>(step)?.older_than_days),
            "clearOldScreenshots" => {
                let screenshots: OldScreenshots = settings(step)?;
                let days = screenshots.older_than_days.unwrap_or(default_days(&step.kind));
                self.plan_screenshots(cx, days, &screenshots.folders)
            }
            "clearOldDownloads" => {
                let downloads: OldDownloads = settings(step)?;
                let days = downloads.older_than_days.unwrap_or(default_days(&step.kind));
                self.plan_downloads(cx, days, &downloads.types)
            }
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
        step: &Step,
        items: &[PlanItem],
        cx: &WorkContext<'_>,
        report: &mut dyn FnMut(usize, ItemOutcome),
    ) -> Result<(), String> {
        if step.kind == "emptyRecycleBin" {
            return self.act_recycle_bin(items, cx, report);
        }
        // A Windows Temp folder Handyman couldn't open is cleared as administrator.
        if step.kind == "clearWindowsTemp"
            && let Some(index) = items.iter().position(|item| item.path.is_none())
        {
            let days = settings::<OlderThan>(step)?.older_than_days;
            return self.act_windows_temp_as_admin(days.unwrap_or(default_days(&step.kind)), index, cx, report);
        }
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
            match item.change {
                Change::DeleteForever => delete_item(index, item, path, cx, report),
                Change::ToRecycleBin => self.recycle_item(index, item, path, report),
                _ => report(index, ItemOutcome::Skipped("Cleaning doesn't do that.".into())),
            }
        }
        Ok(())
    }
}

impl Cleaning {
    fn plan_temp(&self, cx: &WorkContext<'_>, days: u32) -> Result<StepPlan, String> {
        let root = self.places.temp.as_ref().ok_or("Couldn't find your Temp folder.")?;
        plan_temp_folder(root, "Temp folder", cx, days)
    }

    /// Things deleted more than `days` ago, or everything when `days` is not set.
    fn plan_recycle_bin(&self, cx: &WorkContext<'_>, days: Option<u32>) -> Result<StepPlan, String> {
        let since = days.map(|days| days_before(cx.now, days));
        let mut plan = StepPlan::default();
        for item in self.bin.list()? {
            if since.is_some_and(|since| item.deleted_at > since) {
                continue;
            }
            plan.items.push(PlanItem {
                change: Change::DeleteForever,
                path: Some(item.original),
                to: None,
                group: "Recycle Bin".into(),
                bytes: item.bytes,
                modified: Some(item.deleted_at),
                detail: None,
            });
        }
        sort(&mut plan);
        Ok(plan)
    }

    /// Screenshots older than `days` that still have the name the screenshot tool gave
    /// them. A renamed screenshot was probably kept on purpose.
    fn plan_screenshots(&self, cx: &WorkContext<'_>, days: u32, folders: &[String]) -> Result<StepPlan, String> {
        let mut plan = StepPlan::default();
        // Each folder, and whether the user added it. ShareX's names count only there.
        let mut roots: Vec<(PathBuf, bool)> = Vec::new();
        if let Some(default) = &self.places.screenshots
            && let Ok(root) = real_path(default)
        {
            roots.push((root, false));
        }
        for folder in folders {
            let folder = expand(folder);
            match real_path(&folder) {
                Ok(root) if !roots.iter().any(|(known, _)| *known == root) => roots.push((root, true)),
                Ok(_) => {}
                Err(_) => plan.skipped.push(skipped(folder, "This folder isn't there.")),
            }
        }

        let cutoff = cutoff(cx.now, days);
        for (root, added) in &roots {
            self.warn_if_cloud(&mut plan, root);
            let group = folder_name(root);
            let group_of = |name: &str| {
                let counts = if *added {
                    looks_like_a_capture(name)
                } else {
                    looks_like_a_screenshot(name)
                };
                counts.then(|| group.clone())
            };
            plan_user_files(cx, &mut plan, root, &group_of, cutoff)?;
            // Organising sorts screenshots into month folders, such as 2026-11.
            for month in subfolders(root, is_month_folder) {
                plan_user_files(cx, &mut plan, &month, &group_of, cutoff)?;
            }
        }
        sort(&mut plan);
        Ok(plan)
    }

    /// Downloads of the chosen kinds older than `days`.
    fn plan_downloads(&self, cx: &WorkContext<'_>, days: u32, types: &[String]) -> Result<StepPlan, String> {
        let root = self
            .places
            .downloads
            .as_ref()
            .ok_or("Couldn't find your Downloads folder.")?;
        let root = real_path(root).map_err(|err| format!("Couldn't open the Downloads folder: {err}."))?;
        let chosen: Vec<&DownloadType> = types.iter().filter_map(|kind| download_type(kind)).collect();
        let group_of = |name: &str| {
            let ending = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
            chosen
                .iter()
                .find(|(_, _, endings)| endings.contains(&ending.as_str()))
                .map(|(_, label, _)| label.to_string())
        };
        let mut plan = StepPlan::default();
        self.warn_if_cloud(&mut plan, &root);
        let cutoff = cutoff(cx.now, days);
        plan_user_files(cx, &mut plan, &root, &group_of, cutoff)?;
        // Organising sorts installers and archives into folders of their own.
        for sorted in subfolders(&root, |name| {
            SORTED_DOWNLOADS.iter().any(|known| known.eq_ignore_ascii_case(name))
        }) {
            plan_user_files(cx, &mut plan, &sorted, &group_of, cutoff)?;
        }
        sort(&mut plan);
        Ok(plan)
    }

    fn warn_if_cloud(&self, plan: &mut StepPlan, root: &Path) {
        if plan.warning.is_none() && cloud_folder(root, &self.places.cloud_roots).is_some() {
            plan.warning = Some(format!(
                "{} is in OneDrive. Anything sent to the Recycle Bin from there is deleted from OneDrive on your other devices too.",
                root.display()
            ));
        }
    }

    /// Sends one of the user's files to the Recycle Bin, if it hasn't changed since the plan.
    fn recycle_item(&self, index: usize, item: &PlanItem, path: &Path, report: &mut dyn FnMut(usize, ItemOutcome)) {
        let Ok(meta) = fs::symlink_metadata(path) else {
            return report(index, ItemOutcome::Skipped("It was already gone.".into()));
        };
        let planned = item.modified.and_then(|when| SystemTime::try_from(when).ok());
        if let (Some(touched), Some(planned)) = (last_touched(&meta), planned)
            && touched > planned
        {
            return report(
                index,
                ItemOutcome::Skipped("It changed after the preview, so it was left.".into()),
            );
        }
        if is_cloud_placeholder(&meta) {
            return report(
                index,
                ItemOutcome::Skipped("Only in OneDrive, not on this PC, so it was left.".into()),
            );
        }
        let outcome = match self.bin.send(path) {
            // Nothing is freed until the Recycle Bin is emptied.
            Ok(()) => ItemOutcome::Done { freed: 0 },
            Err(why) => left_or_failed(why),
        };
        report(index, outcome);
    }

    /// Deletes from the Recycle Bin for good the planned items that are still there.
    fn act_recycle_bin(
        &self,
        items: &[PlanItem],
        cx: &WorkContext<'_>,
        report: &mut dyn FnMut(usize, ItemOutcome),
    ) -> Result<(), String> {
        let mut current: Vec<BinItem> = self.bin.list()?;
        for (index, item) in items.iter().enumerate() {
            if cx.stop.is_stopped() {
                return Ok(());
            }
            let found = current
                .iter()
                .position(|held| Some(&held.original) == item.path.as_ref() && Some(held.deleted_at) == item.modified);
            let Some(found) = found else {
                report(index, ItemOutcome::Skipped("It's no longer in the Recycle Bin.".into()));
                continue;
            };
            let held = current.swap_remove(found);
            let outcome = match self.bin.purge(&held) {
                Ok(()) => ItemOutcome::Done { freed: held.bytes },
                Err(why) => ItemOutcome::Failed(why),
            };
            report(index, outcome);
        }
        Ok(())
    }
}

/// The folders Organising sorts downloads into that can hold installers, archives, disk
/// images and torrents.
const SORTED_DOWNLOADS: &[&str] = &["Installers", "Archives"];

/// The folders directly in `root` whose names `wanted` picks. Links are left out.
fn subfolders(root: &Path, wanted: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| entry.file_name().to_str().is_some_and(&wanted))
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}

/// A month folder Organising makes, such as `2026-11`.
fn is_month_folder(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() == 7
        && bytes[4] == b'-'
        && bytes[..4].iter().chain(&bytes[5..]).all(u8::is_ascii_digit)
        && matches!(name[5..].parse::<u8>(), Ok(1..=12))
}

/// The files directly in `root` that `group_of` picks and that haven't changed since
/// `cutoff`, to go to the Recycle Bin. Subfolders are left alone.
fn plan_user_files(
    cx: &WorkContext<'_>,
    plan: &mut StepPlan,
    root: &Path,
    group_of: &dyn Fn(&str) -> Option<String>,
    cutoff: SystemTime,
) -> Result<(), String> {
    let entries = fs::read_dir(root).map_err(|err| format!("Couldn't read {}: {err}.", root.display()))?;
    for entry in entries {
        if cx.stop.is_stopped() {
            break;
        }
        let Ok((path, meta)) = entry.and_then(|entry| Ok((entry.path(), entry.metadata()?))) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Some(group) = path.file_name().and_then(|name| name.to_str()).and_then(&group_of) else {
            continue;
        };
        let Some(touched) = last_touched(&meta) else {
            continue;
        };
        if touched > cutoff {
            continue;
        }
        let refused = cx.never_touch.check(&path).err().or_else(|| {
            if is_cloud_placeholder(&meta) {
                Some("Only in OneDrive, not on this PC, so Handyman doesn't open it.".into())
            } else if is_partial_download(&path) {
                Some("Still being written.".into())
            } else {
                None
            }
        });
        match refused {
            Some(why) => plan.skipped.push(skipped(path, why)),
            None => {
                let mut item = PlanItem::path(cx.own_files.change(), path, group, meta.len());
                item.modified = Timestamp::try_from(touched).ok();
                plan.items.push(item);
            }
        }
    }
    Ok(())
}

/// Everything in a Temp folder that hasn't changed for `days`, grouped under `group`. A
/// folder counts by the newest thing inside it, so an installer that is still unpacking is
/// left alone.
fn plan_temp_folder(root: &Path, group: &str, cx: &WorkContext<'_>, days: u32) -> Result<StepPlan, String> {
    let root = real_path(root).map_err(|err| format!("Couldn't open {}: {err}.", root.display()))?;
    let cutoff = cutoff(cx.now, days);
    let entries = fs::read_dir(&root).map_err(|err| format!("Couldn't read {}: {err}.", root.display()))?;
    let stop = || cx.stop.is_stopped();

    let mut plan = StepPlan::default();
    for entry in entries {
        if stop() {
            break;
        }
        let Ok((path, meta)) = entry.and_then(|entry| Ok((entry.path(), entry.metadata()?))) else {
            continue;
        };
        let found = handyman_scan::measure(&path, &stop);
        let Some(newest) = found.newest.or_else(|| meta.modified().ok()) else {
            continue;
        };
        if newest > cutoff {
            continue;
        }
        if let Err(why) = cx.never_touch.check(&path) {
            plan.skipped.push(skipped(path, why));
        } else if found.placeholders > 0 {
            plan.skipped
                .push(skipped(path, "Holds OneDrive files that aren't on this PC."));
        } else {
            let mut item = PlanItem::path(Change::DeleteForever, path, group, found.bytes);
            item.modified = Timestamp::try_from(newest).ok();
            plan.items.push(item);
        }
    }
    sort(&mut plan);
    Ok(plan)
}

/// Deletes one Temp item for good. Files inside that changed after the preview, or that
/// another program has open, stay; the rest goes.
fn delete_item(
    index: usize,
    item: &PlanItem,
    path: &Path,
    cx: &WorkContext<'_>,
    report: &mut dyn FnMut(usize, ItemOutcome),
) {
    let planned = item.modified.and_then(|when| SystemTime::try_from(when).ok());
    let removal = delete_forever(path, planned, &|| cx.stop.is_stopped());
    if removal.already_gone {
        return report(index, ItemOutcome::Skipped("It was already gone.".into()));
    }
    if removal.complete() {
        return report(index, ItemOutcome::Done { freed: removal.freed });
    }
    if removal.freed > 0 {
        report(index, ItemOutcome::Done { freed: removal.freed });
    }
    let why = removal
        .why_left
        .unwrap_or_else(|| "Stopped before it was finished.".into());
    let why = match removal.left {
        0 | 1 => why,
        left => format!("{left} things inside were left. {why}"),
    };
    report(index, ItemOutcome::Skipped(why));
}

/// "So it was left" reasons are safety rules at work; anything else is a failure.
fn left_or_failed(why: String) -> ItemOutcome {
    if why.contains("so it was left") || why.ends_with("already gone.") {
        ItemOutcome::Skipped(why)
    } else {
        ItemOutcome::Failed(why)
    }
}

fn download_type(kind: &str) -> Option<&'static DownloadType> {
    DOWNLOAD_TYPES.iter().find(|(id, _, _)| *id == kind)
}

fn cutoff(now: Timestamp, days: u32) -> SystemTime {
    system_time(days_before(now, days))
}

/// `days` before `now`. Past the earliest time there is, the earliest time, which makes
/// nothing old enough to clear.
fn days_before(now: Timestamp, days: u32) -> Timestamp {
    now.checked_sub(SignedDuration::from_hours(i64::from(days) * 24))
        .unwrap_or(Timestamp::MIN)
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

fn folder_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Biggest first, as the preview shows them.
fn sort(plan: &mut StepPlan) {
    plan.items
        .sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
}

#[cfg(test)]
mod tests;
