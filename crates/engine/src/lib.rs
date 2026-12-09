//! The task engine: saves tasks, works out which are due, and runs them.
//!
//! A run goes: check the task can run (its modules are on, its conditions are met), ask
//! each step's module for a plan, stop for a preview or a yes if the plan needs one, then
//! act on the plan and record every item in the activity log. See [`Runner`].
//!
//! The engine has no clock loop and no window. The app calls [`due_tasks`] every half
//! minute and [`startup_tasks`] once at start, and runs what they return.

mod conditions;
mod due;
mod icons;
mod plan;
mod prefs;
mod run;
mod saved;
mod share;
mod undo;
mod updates;

use std::sync::{Mutex, MutexGuard, PoisonError};

use handyman_module::StepError;
use handyman_store::{Store, StoreError};
use handyman_tasks::RecipeError;
use serde::{Deserialize, Serialize};

pub use conditions::{Machine, unmet_condition};
pub use due::{DueTask, due_tasks, startup_tasks};
pub use handyman_module::StopFlag;
pub use icons::{
    ICONS, Icon, IconChange, IconTask, Place, RUN_TASK, START_MENU_FOLDER, icon_changes, icon_file_name, icons,
    run_arguments, set_icons, task_to_run, taskbar_id,
};
pub use plan::{Kept, PlannedStep, TaskPlan, plan_recipe};
pub use prefs::{
    FEWEST_ACTIVITY_DAYS, General, Paused, app_shortcuts, forget_old_runs, general, last_settings, paused,
    set_app_shortcut, set_general, set_last_settings, set_paused, tasks_only_using,
};
pub use run::{ACTION, RunRequest, RunResult, Runner};
pub use saved::{
    Choices, NewFileTask, ShortcutTask, add_never_touch, app_lists, choices, duplicate_task, finish_setup,
    make_ready_made_tasks, module_is_on, modules_on, needs_yes, never_touch_list, never_touch_rules, new_file_tasks,
    own_files, remove_never_touch, save_task, set_app_lists, set_module_on, set_own_files, set_shortcut_dont_ask,
    set_task_enabled, setup_done, shortcut_tasks,
};
pub use share::{
    BACKUP_FORMAT, Backup, Incoming, LARGEST_FILE, RestorePlan, Restored, backup_file, import_recipe, make_backup,
    plan_restore, read_backup, read_recipe, recipe_file, restore_backup, safe_file_name,
};
pub use undo::{Undone, undo_activity};
pub use updates::{
    CHECK_EVERY, LATEST_RELEASE, RELEASES_PAGE, Release, announce_once, checked, daily_check_due, is_newer,
    last_checked, latest_release,
};

/// What started a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StartedBy {
    /// Run now, from the window or the tray.
    Button,
    /// The PC started.
    Startup,
    /// Its schedule came round, or it caught up on a time the PC was off.
    Schedule,
    /// A new file arrived in a watched folder.
    NewFile,
    /// A keyboard shortcut.
    Shortcut,
    /// The shutdown timer ran out.
    Timer,
    /// The task's icon on the desktop, in the Start menu or on the taskbar.
    Icon,
}

impl StartedBy {
    pub fn as_str(self) -> &'static str {
        match self {
            StartedBy::Button => "button",
            StartedBy::Startup => "startup",
            StartedBy::Schedule => "schedule",
            StartedBy::NewFile => "newFile",
            StartedBy::Shortcut => "shortcut",
            StartedBy::Timer => "timer",
            StartedBy::Icon => "icon",
        }
    }

    /// The user asked for this run just now, so they can be asked things, and the
    /// task's conditions (plugged in, idle) don't hold it back.
    pub fn by_the_user(self) -> bool {
        matches!(self, StartedBy::Button | StartedBy::Shortcut | StartedBy::Icon)
    }
}

/// Why the engine couldn't do something. The messages are shown to the user.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("There's no task with id {0}. It may have been deleted.")]
    NoTask(i64),
    #[error("Run {0} wasn't saved in the activity log.")]
    NoRun(i64),
    #[error("Those keys can't be used: {0}")]
    Keys(String),
    #[error("The task can't be read: {0}.")]
    Recipe(#[from] RecipeError),
    /// A task being saved isn't complete, such as a weekly schedule with no days.
    #[error("Check the task: {0}.")]
    Invalid(RecipeError),
    #[error("{0}")]
    Step(#[from] StepError),
    #[error("{0}")]
    Plan(String),
    #[error("Stopped before anything changed.")]
    Stopped,
    #[error("The database had a problem: {0}")]
    Store(#[from] StoreError),
}

pub type Result<T> = std::result::Result<T, EngineError>;

/// Locks the database. A panic elsewhere while it was locked doesn't leave it in a bad
/// state (every change is a single statement or a transaction), so carry on.
pub fn lock(store: &Mutex<Store>) -> MutexGuard<'_, Store> {
    store.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod testing;
