//! Custom tasks: build your own task from When, If and Do, and run a command.
//! Feature list section 1.6.

use std::path::PathBuf;
use std::time::Duration;

use handyman_module::{
    ActionInfo, Change, Guard, ItemOutcome, Module, ModuleInfo, PlanItem, StepPlan, WorkContext, settings,
};
use handyman_tasks::Step;
use serde::Deserialize;

pub mod command;

use command::Ended;

pub struct Custom;

const ACTIONS: &[ActionInfo] = &[ActionInfo::new("runCommand", "Run a command", Guard::None).runs_code()];

/// The longest a command may run: one day.
pub const MAX_MINUTES: u32 = 24 * 60;

/// How long a command may run when the task doesn't say.
pub const DEFAULT_MINUTES: u32 = 10;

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
    /// For a program: its arguments, as typed, the way a shortcut's are.
    pub arguments: Option<String>,
    /// Where it starts. The user's own folder unless set.
    pub working_folder: Option<String>,
    /// Stopped after this many minutes. Ten unless set.
    pub time_limit_minutes: Option<u32>,
    /// The limit in seconds, as recipes saved before phase 7 gave it.
    pub time_limit_seconds: Option<u32>,
    /// In a window of its own, to watch it. Its output isn't kept then.
    #[serde(default)]
    pub visible: bool,
}

impl RunCommand {
    pub fn time_limit(&self) -> Duration {
        match (self.time_limit_minutes, self.time_limit_seconds) {
            (Some(minutes), _) => Duration::from_secs(u64::from(minutes) * 60),
            (None, Some(seconds)) => Duration::from_secs(u64::from(seconds)),
            (None, None) => Duration::from_secs(u64::from(DEFAULT_MINUTES) * 60),
        }
    }

    /// Where it starts: the folder given, with `%NAME%` variables filled in, or the user's
    /// own folder.
    pub fn folder(&self) -> PathBuf {
        match self
            .working_folder
            .as_deref()
            .map(str::trim)
            .filter(|folder| !folder.is_empty())
        {
            Some(folder) => handyman_safety::expand_vars(folder),
            None => std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .map_or_else(|| PathBuf::from("."), PathBuf::from),
        }
    }

    /// The command as the activity log and the preview show it, such as
    /// "PowerShell: robocopy C:\Notes D:\Backup /MIR".
    pub fn describe(&self) -> String {
        let command = self.command.trim();
        match self.shell {
            Shell::PowerShell => format!("PowerShell: {command}"),
            Shell::CommandPrompt => format!("Command Prompt: {command}"),
            Shell::Program => match self.arguments.as_deref().map(str::trim).filter(|text| !text.is_empty()) {
                Some(arguments) => format!("{command} {arguments}"),
                None => command.to_string(),
            },
        }
    }
}

/// "10 minutes", "1 hour 30 minutes", "45 seconds".
fn duration_words(limit: Duration) -> String {
    let seconds = limit.as_secs();
    let plural = |n: u64, word: &str| {
        if n == 1 {
            format!("1 {word}")
        } else {
            format!("{n} {word}s")
        }
    };
    match (seconds / 3600, seconds % 3600 / 60, seconds % 60) {
        (0, 0, s) => plural(s, "second"),
        (0, m, 0) => plural(m, "minute"),
        (h, 0, 0) => plural(h, "hour"),
        (0, m, s) => format!("{} {}", plural(m, "minute"), plural(s, "second")),
        (h, m, _) => format!("{} {}", plural(h, "hour"), plural(m, "minute")),
    }
}

impl Module for Custom {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "custom",
            name: "Custom tasks",
            summary: "Run a command or program as a step in any task.",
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
            return Err(match run.shell {
                Shell::Program => "Pick the program to run.".into(),
                _ => "Type the command to run.".into(),
            });
        }
        match (run.time_limit_minutes, run.time_limit_seconds) {
            (Some(0), _) | (None, Some(0)) => Err("The time limit needs to be at least 1 minute.".into()),
            (Some(minutes), _) if minutes > MAX_MINUTES => Err("The time limit can be one day at most.".into()),
            (None, Some(seconds)) if seconds > MAX_MINUTES * 60 => Err("The time limit can be one day at most.".into()),
            _ => Ok(()),
        }
    }

    /// One item: the command. A folder that isn't there, or a program that can't be
    /// found, stops it here, before anything runs.
    fn plan(&self, step: &Step, _cx: &WorkContext<'_>) -> Result<StepPlan, String> {
        let run: RunCommand = settings(step)?;
        let folder = run.folder();
        if !folder.is_dir() {
            return Err(format!("The folder to start in, {}, isn't there.", folder.display()));
        }
        if run.shell == Shell::Program {
            let program = handyman_safety::expand_vars(run.command.trim());
            // A bare name, such as "robocopy", is found on the PATH when it starts.
            let is_path = program.components().count() > 1;
            if is_path && !program.is_file() {
                return Err(format!("The program {} isn't there.", program.display()));
            }
        }
        Ok(StepPlan {
            items: vec![PlanItem {
                change: Change::RunCommand,
                path: None,
                to: None,
                group: "Commands".into(),
                bytes: 0,
                modified: None,
                detail: Some(run.describe()),
            }],
            ..StepPlan::default()
        })
    }

    /// Runs the command and keeps its last 200 lines of output. An exit code other than
    /// 0, or reaching the time limit, fails the run.
    fn act(
        &self,
        step: &Step,
        items: &[PlanItem],
        cx: &WorkContext<'_>,
        report: &mut dyn FnMut(usize, ItemOutcome),
    ) -> Result<(), String> {
        if items.is_empty() || cx.stop.is_stopped() {
            return Ok(());
        }
        let run: RunCommand = settings(step)?;
        let limit = run.time_limit();
        let folder = run.folder();
        cx.prompt.progress(&format!("Running {}…", run.describe()));
        let ran = command::run(&run, &folder, limit, cx.stop).map_err(|error| match run.shell {
            Shell::Program => format!("{} couldn't be started: {error}", run.command.trim()),
            Shell::PowerShell => format!("PowerShell couldn't be started: {error}"),
            Shell::CommandPrompt => format!("Command Prompt couldn't be started: {error}"),
        })?;
        let failure = match ran.ended {
            Ended::Exited(Some(0)) | Ended::Stopped => None,
            Ended::Exited(Some(code)) => Some(format!("It ended with exit code {code}.")),
            Ended::Exited(None) => Some("It ended without an exit code.".to_string()),
            Ended::TimedOut => Some(format!(
                "It was stopped at its time limit of {}.",
                duration_words(limit)
            )),
        };
        // The log line names the command, since the item has no file to show.
        let what = run.describe();
        match (&failure, ran.ended) {
            (_, Ended::Stopped) => report(0, ItemOutcome::Skipped(format!("{what} · Stopped before it finished."))),
            (Some(why), _) => report(0, ItemOutcome::Failed(format!("{what} · {why}"))),
            (None, _) => report(0, ItemOutcome::Done { freed: 0 }),
        }
        match ran.text() {
            Some(text) => report(0, ItemOutcome::Output(text)),
            None if run.visible => report(
                0,
                ItemOutcome::Output("It ran in its own window, so its output wasn't kept.".into()),
            ),
            None => {}
        }
        failure.map_or(Ok(()), Err)
    }
}

#[cfg(test)]
mod tests;
