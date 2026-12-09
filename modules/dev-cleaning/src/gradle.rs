//! Gradle cleanup, in Gradle's own folder (`%USERPROFILE%\.gradle`): old Gradle versions
//! and their caches, old build cache entries and old daemon logs. Task library, section 2.
//!
//! Gradle clears some of its cache itself, but the versions its wrapper downloads pile
//! up, often 150 MB or more each. Every version a project in the user's project folders
//! asks for stays, and so does the newest one. Nothing is touched while Android Studio or
//! a Gradle daemon is running.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use handyman_module::{Change, PlanItem, StepPlan, WorkContext};
use handyman_safety::{expand_vars, real_path};
use handyman_win::Program;
use jiff::Timestamp;
use serde::Deserialize;

use crate::aged::plan_old_files;
use crate::{MAX_DEPTH, skipped};

/// Build cache entries unused for this long go, unless the task says otherwise.
pub const BUILD_CACHE_DAYS: u32 = 30;

/// Daemon logs older than this go.
pub const DAEMON_LOG_DAYS: u32 = 7;

/// The groups the preview shows. The run tells the items apart by them.
pub(crate) const OLD_VERSIONS: &str = "Old Gradle versions";
pub(crate) const BUILD_CACHE: &str = "Build cache";
pub(crate) const DAEMON_LOGS: &str = "Daemon logs";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GradleCleanup {
    /// Where your projects are. The Gradle versions they ask for are kept.
    pub roots: Vec<String>,
    /// Build cache entries unused for this many days go. 30 unless set.
    pub build_cache_days: Option<u32>,
}

/// Why Gradle's files are left alone right now, if they are.
pub(crate) fn busy(home: &Path, running: &[Program]) -> Option<String> {
    if running
        .iter()
        .any(|program| matches!(program.exe.as_str(), "studio64.exe" | "studio.exe" | "studio"))
    {
        return Some("Android Studio is open, so Gradle's files are left alone this time.".into());
    }
    // A Gradle daemon is a Java program; its log, daemon-<process id>.out.log, says which.
    let java: Vec<u32> = running
        .iter()
        .filter(|program| program.exe.starts_with("java"))
        .map(|program| program.pid)
        .collect();
    if java.is_empty() {
        return None;
    }
    let daemon_running = subfolders(&home.join("daemon")).iter().any(|version| {
        fs::read_dir(version).into_iter().flatten().flatten().any(|log| {
            log.file_name()
                .to_str()
                .and_then(daemon_log_pid)
                .is_some_and(|pid| java.contains(&pid))
        })
    });
    daemon_running.then(|| "A Gradle daemon is running, so Gradle's files are left alone this time.".into())
}

/// The process id in a daemon log's name, such as `daemon-4120.out.log`.
fn daemon_log_pid(name: &str) -> Option<u32> {
    name.strip_prefix("daemon-")?.strip_suffix(".out.log")?.parse().ok()
}

/// A daemon log, such as `daemon-4120.out.log`.
pub(crate) fn is_daemon_log(name: &str) -> bool {
    daemon_log_pid(name).is_some()
}

/// A build cache entry: a file named by its key, 32 or more hex digits. Gradle's lock
/// and properties files there are never one.
pub(crate) fn is_cache_entry(name: &str) -> bool {
    (32..=64).contains(&name.len()) && name.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The Gradle version a wrapper asks for, from `gradle-wrapper.properties`, such as "8.5"
/// for `distributionUrl=https\://services.gradle.org/distributions/gradle-8.5-bin.zip`.
pub fn wrapper_version(properties: &str) -> Option<String> {
    let url = properties.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "distributionUrl").then_some(value.trim())
    })?;
    let file = url.rsplit('/').next()?;
    let version = file
        .strip_prefix("gradle-")?
        .strip_suffix("-bin.zip")
        .or_else(|| file.strip_prefix("gradle-")?.strip_suffix("-all.zip"))?;
    (!version.is_empty()).then(|| version.to_string())
}

/// The version in a `wrapper\dists` folder's name, such as "8.5" for `gradle-8.5-bin`.
pub fn dist_version(name: &str) -> Option<&str> {
    let rest = name.strip_prefix("gradle-")?;
    let version = rest.strip_suffix("-bin").or_else(|| rest.strip_suffix("-all"))?;
    version.starts_with(|c: char| c.is_ascii_digit()).then_some(version)
}

/// Orders Gradle versions: 8.10 after 8.9, and 8.6-rc-1 before 8.6.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    fn key(version: &str) -> (Vec<u64>, bool, Vec<u64>) {
        let (release, pre) = match version.split_once('-') {
            Some((release, pre)) => (release, Some(pre)),
            None => (version, None),
        };
        let numbers = |text: &str| -> Vec<u64> {
            text.split(|c: char| !c.is_ascii_digit())
                .filter_map(|part| part.parse().ok())
                .collect()
        };
        (numbers(release), pre.is_none(), pre.map(numbers).unwrap_or_default())
    }
    key(a).cmp(&key(b))
}

/// Folders a project's wrapper is never in, so the search doesn't go into them.
const NOT_PROJECTS: &[&str] = &[
    ".git",
    ".gradle",
    ".idea",
    ".dart_tool",
    ".venv",
    "venv",
    "node_modules",
    "build",
    "target",
    "dist",
    "obj",
    "bin",
];

/// The Gradle versions the projects under `roots` ask for, each with the first project
/// that does. Links are never followed.
pub fn wanted_versions(roots: &[PathBuf], stop: &dyn Fn() -> bool) -> BTreeMap<String, PathBuf> {
    fn walk(dir: &Path, depth: u32, found: &mut BTreeMap<String, PathBuf>, stop: &dyn Fn() -> bool) {
        if stop() || depth > MAX_DEPTH {
            return;
        }
        let properties = dir.join("gradle").join("wrapper").join("gradle-wrapper.properties");
        if let Some(version) = fs::read_to_string(properties).ok().as_deref().and_then(wrapper_version) {
            found.entry(version).or_insert_with(|| dir.to_path_buf());
        }
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            let name = entry.file_name();
            if !kind.is_dir() || kind.is_symlink() || name.to_str().is_none_or(|name| NOT_PROJECTS.contains(&name)) {
                continue;
            }
            walk(&entry.path(), depth + 1, found, stop);
        }
    }
    let mut found = BTreeMap::new();
    for root in roots {
        walk(root, 0, &mut found, stop);
    }
    found
}

/// What Gradle cleanup would delete in `home`, Gradle's folder.
pub(crate) fn plan_gradle(
    home: &Path,
    settings: &GradleCleanup,
    cx: &WorkContext<'_>,
    running: &[Program],
) -> StepPlan {
    let mut plan = StepPlan::default();
    if !home.is_dir() {
        plan.skipped.push(skipped(
            home,
            "Gradle's folder isn't there, so there's nothing to clean.",
        ));
        return plan;
    }
    if let Some(why) = busy(home, running) {
        plan.skipped.push(skipped(home, why));
        return plan;
    }
    let stop = || cx.stop.is_stopped();
    let roots: Vec<PathBuf> = settings
        .roots
        .iter()
        .filter(|root| !root.trim().is_empty())
        .filter_map(|root| real_path(&expand_vars(root)).ok())
        .collect();
    let wanted = wanted_versions(&roots, &stop);
    plan_old_versions(home, &wanted, cx, &mut plan);

    let days = settings.build_cache_days.unwrap_or(BUILD_CACHE_DAYS);
    let cache = home.join("caches").join("build-cache-1");
    plan_old_files(
        &cache,
        BUILD_CACHE,
        is_cache_entry,
        days,
        ("entry", "entries"),
        cx,
        &mut plan,
    );
    for version in subfolders(&home.join("daemon")) {
        plan_old_files(
            &version,
            DAEMON_LOGS,
            is_daemon_log,
            DAEMON_LOG_DAYS,
            ("log", "logs"),
            cx,
            &mut plan,
        );
    }
    plan.items
        .sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
    plan
}

/// The wrapper's downloaded versions no project asks for, except the newest, and each
/// one's cache.
fn plan_old_versions(home: &Path, wanted: &BTreeMap<String, PathBuf>, cx: &WorkContext<'_>, plan: &mut StepPlan) {
    let stop = || cx.stop.is_stopped();
    let found: Vec<(String, PathBuf)> = subfolders(&home.join("wrapper").join("dists"))
        .into_iter()
        .filter_map(|path| {
            let version = dist_version(path.file_name()?.to_str()?)?.to_string();
            Some((version, path))
        })
        .collect();
    let newest = found
        .iter()
        .map(|(version, _)| version.as_str())
        .max_by(|a, b| compare_versions(a, b))
        .map(str::to_string);
    for (version, path) in found {
        if let Some(project) = wanted.get(&version) {
            plan.skipped.push(skipped(
                path,
                format!("Kept: {} uses Gradle {version}.", project.display()),
            ));
            continue;
        }
        if newest.as_deref() == Some(version.as_str()) {
            plan.skipped
                .push(skipped(path, format!("Kept: Gradle {version} is the newest one here.")));
            continue;
        }
        let cache = home.join("caches").join(&version);
        for (folder, detail) in [
            (
                path,
                format!("Gradle {version}. A project that asks for it downloads it again."),
            ),
            (cache, format!("Gradle {version}'s own cache")),
        ] {
            if !folder.is_dir() {
                continue;
            }
            if let Err(why) = cx.never_touch.check(&folder) {
                plan.skipped.push(skipped(folder, why));
                continue;
            }
            let measured = handyman_scan::measure(&folder, &stop);
            let mut item = PlanItem::path(Change::DeleteForever, folder, OLD_VERSIONS, measured.bytes);
            item.modified = measured.newest.and_then(|when| Timestamp::try_from(when).ok());
            item.detail = Some(detail);
            plan.items.push(item);
        }
    }
}

/// The folders directly in `folder`, links left out, sorted.
pub(crate) fn subfolders(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir() && !kind.is_symlink()))
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}
