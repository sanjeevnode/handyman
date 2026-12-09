//! Package manager caches. Where a tool is installed, Handyman runs its own clean command,
//! which knows what is safe to remove, and measures the cache before and after. Cargo
//! has no clean command, so its downloaded crates older than N days are deleted instead.
//! Task library, section 2.

use std::path::{Path, PathBuf};
use std::time::Duration;

use handyman_module::{Change, ItemOutcome, PlanItem, SkippedItem, StepPlan, WorkContext};
use handyman_safety::size_text;
use serde::Deserialize;

use crate::Places;
use crate::aged::plan_old_files;
use crate::gradle::subfolders;

/// How long one clean command may take.
pub const TOOL_LIMIT: Duration = Duration::from_secs(10 * 60);

/// Downloaded crates older than this go, unless the task says otherwise.
pub const CARGO_DAYS: u32 = 30;

/// The group Cargo's crates are shown under. The run tells them apart by it.
pub(crate) const CARGO: &str = "Cargo";

/// Starts a program without a window and waits, up to a time limit. True if it ended
/// well. [`handyman_win::run_quietly`], or a stand-in in tests.
pub type RunToolFn = fn(&Path, &[&str], Duration) -> std::io::Result<bool>;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageCaches {
    /// Which package managers, by id from [`crate::PACKAGE_TOOLS`].
    pub tools: Vec<String>,
    /// Cargo's downloaded crates older than this go. 30 unless set.
    pub cargo_older_than_days: Option<u32>,
}

/// A package manager with a clean command.
pub struct Tool {
    pub id: &'static str,
    /// As the preview groups it.
    pub name: &'static str,
    /// Its program's file names, looked for in each folder on PATH in turn. On Windows
    /// only names with an ending count: `npm` there is a script for other shells.
    programs: &'static [&'static str],
    args: &'static [&'static str],
    /// What runs, as the preview shows it.
    pub shown: &'static str,
    /// Where its cache is.
    cache: fn(&Places) -> Vec<PathBuf>,
    /// The command only removes what no project uses, so not all of the cache goes.
    partial: bool,
}

fn local(places: &Places, path: &str) -> Vec<PathBuf> {
    places.local_app_data.iter().map(|local| local.join(path)).collect()
}

pub const TOOLS: &[Tool] = &[
    Tool {
        id: "npm",
        name: "npm",
        programs: &["npm.cmd", "npm"],
        args: &["cache", "clean", "--force"],
        shown: "npm cache clean --force",
        cache: |places| local(places, "npm-cache/_cacache"),
        partial: false,
    },
    Tool {
        id: "pnpm",
        name: "pnpm",
        programs: &["pnpm.cmd", "pnpm.exe", "pnpm"],
        args: &["store", "prune"],
        shown: "pnpm store prune",
        cache: |places| local(places, "pnpm/store"),
        partial: true,
    },
    Tool {
        id: "yarn",
        name: "Yarn",
        programs: &["yarn.cmd", "yarn"],
        args: &["cache", "clean"],
        shown: "yarn cache clean",
        cache: |places| local(places, "Yarn/Cache"),
        partial: false,
    },
    Tool {
        id: "pip",
        name: "pip",
        programs: &["pip.exe", "pip3.exe", "pip", "pip3"],
        args: &["cache", "purge"],
        shown: "pip cache purge",
        cache: |places| local(places, "pip/cache"),
        partial: false,
    },
    Tool {
        id: "dart",
        name: "Dart and Flutter",
        programs: &["dart.exe", "dart.bat", "dart"],
        args: &["pub", "cache", "clean", "--force"],
        shown: "dart pub cache clean",
        cache: |places| local(places, "Pub/Cache"),
        partial: false,
    },
    Tool {
        id: "nuget",
        name: "NuGet",
        programs: &["dotnet.exe", "dotnet"],
        args: &["nuget", "locals", "all", "--clear"],
        shown: "dotnet nuget locals all --clear",
        cache: |places| {
            let mut found: Vec<PathBuf> = places
                .profile
                .iter()
                .map(|profile| profile.join(".nuget/packages"))
                .collect();
            found.extend(local(places, "NuGet/v3-cache"));
            found.extend(local(places, "NuGet/plugins-cache"));
            found
        },
        partial: false,
    },
];

/// What the Dart and Flutter step says while it waits for a look.
pub const DART_WARNING: &str = "Clearing Dart's package cache means running flutter pub get, or dart pub get, in every project afterwards, so this waits for a look each time.";

/// The first of `names` in the first folder that has one.
pub(crate) fn find_program(folders: &[PathBuf], names: &[&str]) -> Option<PathBuf> {
    folders.iter().find_map(|folder| {
        names
            .iter()
            .filter(|name| !cfg!(windows) || name.contains('.'))
            .map(|name| folder.join(name))
            .find(|path| path.is_file())
    })
}

fn measure(folders: &[PathBuf], cx: &WorkContext<'_>) -> u64 {
    folders
        .iter()
        .map(|folder| handyman_scan::measure(folder, &|| cx.stop.is_stopped()).bytes)
        .sum()
}

/// What clearing the chosen caches would do.
pub(crate) fn plan_caches(places: &Places, settings: &PackageCaches, cx: &WorkContext<'_>) -> StepPlan {
    let mut plan = StepPlan::default();
    let chosen = |id: &str| settings.tools.iter().any(|tool| tool == id);
    for tool in TOOLS.iter().filter(|tool| chosen(tool.id)) {
        let not_this = |why: String| SkippedItem { path: None, why };
        let Some(_) = find_program(&places.tool_folders, tool.programs) else {
            plan.skipped.push(not_this(format!(
                "{} isn't installed, so there's no cache to clear.",
                tool.name
            )));
            continue;
        };
        let folders: Vec<PathBuf> = (tool.cache)(places)
            .into_iter()
            .filter(|folder| folder.is_dir())
            .collect();
        let bytes = measure(&folders, cx);
        if bytes == 0 {
            plan.skipped.push(not_this(format!("{}'s cache is empty.", tool.name)));
            continue;
        }
        if let Some(why) = folders.iter().find_map(|folder| cx.never_touch.check(folder).err()) {
            plan.skipped.push(SkippedItem {
                path: folders.first().cloned(),
                why,
            });
            continue;
        }
        let detail = if tool.partial {
            format!(
                "{}. Only packages no project uses go; the store holds {} now.",
                tool.shown,
                size_text(bytes)
            )
        } else if tool.id == "dart" {
            format!("{}. Every project needs flutter pub get afterwards.", tool.shown)
        } else {
            tool.shown.to_string()
        };
        plan.items.push(PlanItem {
            change: Change::RunCommand,
            path: folders.first().cloned(),
            to: None,
            group: tool.name.into(),
            bytes: if tool.partial { 0 } else { bytes },
            modified: None,
            detail: Some(detail),
        });
        if tool.id == "dart" {
            plan.ask_first = true;
            plan.warning = Some(DART_WARNING.into());
        }
    }
    if chosen("cargo") {
        let days = settings.cargo_older_than_days.unwrap_or(CARGO_DAYS);
        let before = plan.items.len();
        match places
            .cargo_home
            .as_ref()
            .map(|home| home.join("registry").join("cache"))
        {
            Some(cache) if cache.is_dir() => {
                for index in subfolders(&cache) {
                    plan_old_files(
                        &index,
                        CARGO,
                        is_crate,
                        days,
                        ("downloaded crate", "downloaded crates"),
                        cx,
                        &mut plan,
                    );
                }
                for item in &mut plan.items[before..] {
                    if let Some(detail) = &mut item.detail {
                        detail.push_str(". Cargo downloads them again when a project needs them.");
                    }
                }
            }
            _ => plan.skipped.push(SkippedItem {
                path: None,
                why: "Cargo isn't installed, so there's no cache to clear.".into(),
            }),
        }
    }
    plan
}

/// A crate Cargo downloaded, such as `serde-1.0.200.crate`.
pub(crate) fn is_crate(name: &str) -> bool {
    name.ends_with(".crate")
}

/// Runs one tool's clean command and says what it freed.
pub(crate) fn clear_with_tool(places: &Places, item: &PlanItem, run: RunToolFn, cx: &WorkContext<'_>) -> ItemOutcome {
    let Some(tool) = TOOLS.iter().find(|tool| tool.name == item.group) else {
        return ItemOutcome::Skipped("Nothing to do.".into());
    };
    let Some(program) = find_program(&places.tool_folders, tool.programs) else {
        return ItemOutcome::Skipped(format!("{} isn't installed any more.", tool.name));
    };
    let folders: Vec<PathBuf> = (tool.cache)(places);
    let before = measure(&folders, cx);
    match run(&program, tool.args, TOOL_LIMIT) {
        Ok(true) => ItemOutcome::Done {
            freed: before.saturating_sub(measure(&folders, cx)),
        },
        Ok(false) => ItemOutcome::Failed(format!(
            "{} didn't finish well, or took longer than 10 minutes.",
            tool.shown
        )),
        Err(error) => ItemOutcome::Failed(format!("{} couldn't start: {error}.", tool.name)),
    }
}
