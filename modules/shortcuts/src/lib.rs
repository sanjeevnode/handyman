//! Keyboard shortcuts: shortcuts that work anywhere, the quick menu and the confirmation
//! box. Feature list section 1.7. A task's own shortcut works now (the app registers
//! them); the ready-made shortcuts, the quick menu and the confirmation box come in phase 5.
//!
//! This module owns no task actions. It starts other modules' actions, so turning it off
//! only turns off the shortcuts.

use handyman_module::{ActionInfo, Module, ModuleInfo};
use handyman_tasks::Step;

pub struct Shortcuts;

/// What a ready-made shortcut starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// An action another module owns, by its step type.
    Action(&'static str),
    /// Runs every enabled cleaning task now.
    CleanUpNow,
    /// Opens the quick menu.
    QuickMenu,
}

/// The ready-made shortcuts: Win + Ctrl + Alt + a letter. See the task library, section 7.
pub const DEFAULTS: &[(&str, Target)] = &[
    ("Win+Ctrl+Alt+S", Target::Action("shutDown")),
    ("Win+Ctrl+Alt+R", Target::Action("restart")),
    ("Win+Ctrl+Alt+Q", Target::Action("closeEverything")),
    ("Win+Ctrl+Alt+C", Target::CleanUpNow),
    ("Win+Ctrl+Alt+T", Target::Action("shutdownTimer")),
    ("Win+Ctrl+Alt+H", Target::QuickMenu),
];

impl Module for Shortcuts {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "shortcuts",
            name: "Keyboard shortcuts",
            summary: "Run any task with keys you pick, anywhere, even with the window closed. Ready-made shortcuts and the Win+Ctrl+Alt+H quick menu come in phase 5.",
            on_by_default: true,
            // Task shortcuts work from phase 2; the ready-made ones and the quick menu in phase 5.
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
