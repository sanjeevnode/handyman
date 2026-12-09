//! Custom tasks: build your own task from When, If and Do, and run a command.
//! Feature list section 1.6. Works from phase 7.

use handyman_module::{ActionInfo, Guard, Module, ModuleInfo, settings};
use handyman_tasks::Step;
use serde::Deserialize;

pub struct Custom;

const ACTIONS: &[ActionInfo] = &[ActionInfo::new("runCommand", "Run a command", Guard::None)];

/// The longest a command may run: one day.
pub const MAX_SECONDS: u32 = 24 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shell {
    PowerShell,
    CommandPrompt,
    /// Start a program directly, with no shell.
    Program,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunCommand {
    pub shell: Shell,
    /// The command line, or the program's path for `Program`.
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub working_folder: Option<String>,
    /// Stopped after this long. Five minutes unless set.
    pub time_limit_seconds: Option<u32>,
}

impl Module for Custom {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "custom",
            name: "Custom tasks",
            summary: "Build your own task from When, If and Do, including running a command or program.",
            on_by_default: true,
            phase: 7,
        }
    }

    fn actions(&self) -> &'static [ActionInfo] {
        ACTIONS
    }

    fn check_step(&self, step: &Step) -> Result<(), String> {
        let run: RunCommand = settings(step)?;
        if run.command.trim().is_empty() {
            return Err("Type the command to run.".into());
        }
        match run.time_limit_seconds {
            Some(0) => Err("The time limit needs to be at least 1 second.".into()),
            Some(seconds) if seconds > MAX_SECONDS => Err("The time limit can be one day at most.".into()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(json: &str) -> Result<(), String> {
        Custom.check_step(&serde_json::from_str(json).unwrap())
    }

    #[test]
    fn a_command_is_required() {
        assert!(
            check(r#"{"type":"runCommand","shell":"powerShell","command":"robocopy C:\\notes D:\\notes"}"#).is_ok()
        );
        assert!(check(r#"{"type":"runCommand","shell":"powerShell","command":"  "}"#).is_err());
    }

    #[test]
    fn time_limit_is_bounded() {
        assert!(check(r#"{"type":"runCommand","shell":"program","command":"x","timeLimitSeconds":0}"#).is_err());
        assert!(check(r#"{"type":"runCommand","shell":"program","command":"x","timeLimitSeconds":90000}"#).is_err());
    }
}
