//! Keyboard shortcuts: shortcuts that work anywhere, the quick menu and the confirmation
//! box. Feature list section 1.7. The app registers each task's own shortcut, and the
//! three of its own below: the quick menu, the shutdown timer and Clean up now.
//!
//! This module owns no task actions. It starts other modules' actions, so turning it off
//! only turns off the shortcuts.

use handyman_module::{ActionInfo, Module, ModuleInfo};
use handyman_tasks::Step;

pub struct Shortcuts;

/// What a ready-made shortcut starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A ready-made task, by its id. The shortcut is the task's own, so the user can
    /// change it on the task.
    Task(&'static str),
    /// Runs every turned-on task that only cleans, now.
    CleanUpNow,
    /// Asks how long until the PC shuts down.
    Timer,
    /// Opens the quick menu.
    QuickMenu,
}

/// The ready-made shortcuts: Win + Ctrl + Alt + a letter. See the task library, section 7.
pub const DEFAULTS: &[(&str, Target)] = &[
    ("Win+Ctrl+Alt+S", Target::Task("shut-down")),
    ("Win+Ctrl+Alt+R", Target::Task("restart")),
    ("Win+Ctrl+Alt+Q", Target::Task("close-everything")),
    ("Win+Ctrl+Alt+C", Target::CleanUpNow),
    ("Win+Ctrl+Alt+T", Target::Timer),
    ("Win+Ctrl+Alt+H", Target::QuickMenu),
];

/// The shortcuts the app owns, rather than a task.
pub fn app_shortcuts() -> impl Iterator<Item = (&'static str, Target)> {
    DEFAULTS
        .iter()
        .copied()
        .filter(|(_, target)| !matches!(target, Target::Task(_)))
}

impl Module for Shortcuts {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "shortcuts",
            name: "Keyboard shortcuts",
            summary: "Run any task with keys you pick, from anywhere, even with the window closed.",
            on_by_default: true,
            // Task shortcuts work from phase 2; the app's own and the quick menu from phase 5.
            phase: 2,
        }
    }

    fn actions(&self) -> &'static [ActionInfo] {
        &[]
    }

    fn check_step(&self, step: &Step) -> Result<(), String> {
        Err(format!("Keyboard shortcuts has no action called \"{}\".", step.kind))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_uses_win_ctrl_alt_and_a_different_key() {
        let mut keys: Vec<&str> = DEFAULTS.iter().map(|(keys, _)| *keys).collect();
        assert!(keys.iter().all(|k| k.starts_with("Win+Ctrl+Alt+")));
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), DEFAULTS.len());
    }
}
