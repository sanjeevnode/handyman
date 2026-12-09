//! Planning and acting: what a module does when a task runs.
//!
//! A run has two halves. [`Module::plan`](crate::Module::plan) looks and changes nothing:
//! it returns the items a step would change, with sizes, and the items it found but
//! will leave alone, with the reason. That plan is what the Preview screen shows.
//! [`Module::act`](crate::Module::act) then works through the items, checking the
//! [`StopFlag`] between them and reporting each one as it goes.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use handyman_safety::NeverTouch;
use handyman_tasks::Condition;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// Set when the user presses Stop. Cheap to clone; every clone sees the same flag.
#[derive(Debug, Clone, Default)]
pub struct StopFlag(Arc<AtomicBool>);

impl StopFlag {
    pub fn new() -> Self {
        Self::default()
    }

    /// Asks the work to stop at the next item.
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// What a module gets while planning and acting.
pub struct WorkContext<'a> {
    /// Check this in long scans and between items, and return early when it is set.
    pub stop: &'a StopFlag,
    /// The task's conditions. Most are checked by the engine before planning starts;
    /// filters such as "project not changed for 14 days" are for the module to apply.
    pub conditions: &'a [Condition],
    /// Where Handyman never deletes or moves anything: Windows' own folders, the user
    /// folder itself, and the user's never-touch list. Check every path, in the plan and
    /// again just before changing it.
    pub never_touch: &'a NeverTouch,
    /// The time the work counts from, as in "older than 30 days".
    pub now: Timestamp,
    /// The user's app lists: what Close everything never closes, and what else it closes.
    pub apps: &'a AppLists,
    /// What happens to the user's own files, such as old screenshots, when a task clears them.
    pub own_files: OwnFiles,
    /// The person at the PC, when they are watching the run: the confirmation box shows
    /// progress and asks about apps that won't close. [`Unseen`] when nobody is.
    pub prompt: &'a dyn Prompt,
}

/// The user's app lists, from Settings. Program names, such as "slack.exe".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppLists {
    /// Apps Close everything never closes.
    #[serde(default)]
    pub never_close: Vec<String>,
    /// Background programs Close everything closes too, such as chat apps or game launchers.
    #[serde(default)]
    pub also_close: Vec<String>,
}

impl AppLists {
    /// Empty lists, for work that doesn't close apps.
    pub fn none() -> &'static AppLists {
        static NONE: AppLists = AppLists {
            never_close: Vec::new(),
            also_close: Vec::new(),
        };
        &NONE
    }
}

/// What happens to the user's own files (screenshots, Downloads) when a task clears them.
/// Files the PC makes again, such as Temp files, are always deleted for good.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OwnFiles {
    /// To the Recycle Bin, where they can be got back. Undo works for 30 days.
    #[default]
    RecycleBin,
    /// Deleted for good, which frees the space at once. No undo.
    DeleteForever,
}

impl OwnFiles {
    /// How one of the user's own files is cleared.
    pub fn change(self) -> Change {
        match self {
            OwnFiles::RecycleBin => Change::ToRecycleBin,
            OwnFiles::DeleteForever => Change::DeleteForever,
        }
    }
}

/// What to do about apps that didn't close when asked, usually because of a "Save
/// changes?" box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Stuck {
    /// Give them longer, then ask again.
    Wait,
    /// End them now. Unsaved work in them is lost.
    ForceClose,
    /// Stop here: leave them open and don't go on, so a shut down doesn't happen either.
    Cancel,
    /// Leave them open and go on. What happens when nobody is there to answer.
    Leave,
}

/// The person watching a run, if anyone is.
pub trait Prompt: Send + Sync {
    /// What the run is doing now, such as "Closing apps…".
    fn progress(&self, what: &str) {
        let _ = what;
    }

    /// Asks what to do about apps that didn't close, by name. Blocks until answered.
    fn stuck(&self, apps: &[String]) -> Stuck {
        let _ = apps;
        Stuck::Leave
    }

    /// The last moment to cancel before the PC shuts down, restarts or signs out, such as
    /// "Shutting down in 10 seconds". Blocks until the time is up. False if the user
    /// cancelled.
    fn last_chance(&self, what: &str) -> bool {
        let _ = what;
        true
    }
}

/// Nobody is watching: no progress, and apps that won't close are left open.
pub struct Unseen;

impl Prompt for Unseen {}

/// What will happen to an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    /// Deleted for good. Only for things the computer can make again, such as temp files
    /// and build folders.
    DeleteForever,
    /// Sent to the Recycle Bin, where the user can get it back.
    ToRecycleBin,
    /// Moved to `to`. Can be undone from the activity log.
    Move,
    /// An app closed, the same way as clicking its X.
    CloseApp,
    /// A command run.
    RunCommand,
    /// The PC shut down, restarted, put to sleep or locked.
    Power,
}

/// One thing a step will change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanItem {
    pub change: Change,
    /// The file or folder, when the item is one.
    pub path: Option<PathBuf>,
    /// Where it goes, for moves.
    pub to: Option<PathBuf>,
    /// A short label to group by in the preview, such as "node_modules" or "Screenshots".
    pub group: String,
    /// Its size, for deletes and moves. Zero when it has none.
    pub bytes: u64,
    /// When it last changed, if that matters, as in "Last changed 41 days ago".
    pub modified: Option<Timestamp>,
    /// Anything else worth showing, such as an app's name.
    pub detail: Option<String>,
}

impl PlanItem {
    /// An item for a file or folder.
    pub fn path(change: Change, path: impl Into<PathBuf>, group: impl Into<String>, bytes: u64) -> Self {
        PlanItem {
            change,
            path: Some(path.into()),
            to: None,
            group: group.into(),
            bytes,
            modified: None,
            detail: None,
        }
    }
}

/// Something a step found but will leave as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedItem {
    pub path: Option<PathBuf>,
    /// Plain words, such as "In use by Visual Studio Code" or "A OneDrive file that isn't on this PC".
    pub why: String,
}

/// What one step would do.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepPlan {
    pub items: Vec<PlanItem>,
    pub skipped: Vec<SkippedItem>,
    /// Something the user should know before saying yes, such as "This folder is in
    /// OneDrive, so deleting here deletes there too."
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    /// Wait for the user to look before acting, every time, with `warning` saying why.
    /// For changes that cost the user work afterwards, such as clearing a cache every
    /// project needs again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ask_first: bool,
}

impl StepPlan {
    pub fn total_bytes(&self) -> u64 {
        self.items.iter().map(|item| item.bytes).sum()
    }

    /// What it would delete, for good or to the Recycle Bin. Moves keep files, so they
    /// don't count.
    pub fn removed_bytes(&self) -> u64 {
        self.items
            .iter()
            .filter(|item| matches!(item.change, Change::DeleteForever | Change::ToRecycleBin))
            .map(|item| item.bytes)
            .sum()
    }
}

/// How one item went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemOutcome {
    /// Changed as planned. `freed` is the disk space it gave back.
    Done { freed: u64 },
    /// Moved, and where it ended up. That can differ from the plan's `to` when a file of
    /// the same name arrived there since, and a number was added to the name.
    Moved { to: std::path::PathBuf },
    /// Left as it was, and why: it changed since the plan, or is in use now. An item can
    /// be reported twice when part of it went and part stayed: `Done` with what was
    /// freed, then `Skipped` with why the rest stayed.
    Skipped(String),
    /// Tried, and it didn't work.
    Failed(String),
    /// Words to keep in the activity log with the item, such as what a command printed.
    /// Reported as well as how the item went, not instead of it.
    Output(String),
}
