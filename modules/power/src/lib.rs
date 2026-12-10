//! Power and apps: shut down, restart, sleep, lock, close everything and close apps.
//! Feature list section 1.4. The shutdown timer and the Memory page are the app's own,
//! since they are things you set or look at rather than steps of a task.

mod close;
mod pc;
mod vpn;

use std::sync::Arc;

use handyman_module::{
    ActionInfo, Change, Guard, ItemOutcome, LeadIn, Module, ModuleInfo, PlanItem, StepPlan, WorkContext, settings,
};
use handyman_tasks::{Recipe, Step, Trigger};
use serde::Deserialize;
use serde_json::json;

pub use close::{Everything, names, never_closed};
pub use pc::{OpenApp, Pc, PowerOff as Off, Program, ThisPc, keep_notes_in};

pub struct Power {
    pc: Arc<dyn Pc>,
}

impl Power {
    /// The module working on this PC.
    pub fn new() -> Self {
        Power { pc: Arc::new(ThisPc) }
    }

    /// The module working on another PC, such as a pretend one in tests.
    pub fn with_pc(pc: Arc<dyn Pc>) -> Self {
        Power { pc }
    }
}

/// When Windows starts Handyman at sign-in: turns Netskope Client back on if Close
/// everything turned it off before the restart. What to tell the user, if that didn't work.
/// It can take a couple of minutes while Netskope's service starts, so run it on its own
/// thread.
pub fn after_sign_in() -> Option<String> {
    vpn::after_sign_in(&ThisPc)
}

impl Default for Power {
    fn default() -> Self {
        Power::new()
    }
}

const ACTIONS: &[ActionInfo] = &[
    ActionInfo::new("shutDown", "Shut down", Guard::Confirm),
    ActionInfo::new("restart", "Restart", Guard::Confirm),
    ActionInfo::new("signOut", "Sign out", Guard::Confirm),
    ActionInfo::new("sleep", "Sleep", Guard::None),
    ActionInfo::new("hibernate", "Hibernate", Guard::None),
    ActionInfo::new("lock", "Lock", Guard::None),
    ActionInfo::new("closeEverything", "Close everything", Guard::Confirm),
    ActionInfo::new("closeApps", "Close apps", Guard::Confirm),
];

/// Shut down, restart and sign out have the two ticks from the confirmation box.
/// Both are on unless the step says otherwise.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PowerOff {
    #[serde(default = "yes")]
    pub clean_up_first: bool,
    #[serde(default = "yes")]
    pub close_everything_first: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CloseApps {
    /// Program names, such as "slack.exe", or app names, such as "Slack".
    pub apps: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoSettings {}

/// The ready-made tasks and their shortcuts: Win + Ctrl + Alt + a letter.
const READY_MADE: &[(&str, &str, &str, &str)] = &[
    ("shut-down", "Shut down", "shutDown", "Win+Ctrl+Alt+S"),
    ("restart", "Restart", "restart", "Win+Ctrl+Alt+R"),
    (
        "close-everything",
        "Close everything",
        "closeEverything",
        "Win+Ctrl+Alt+Q",
    ),
];

fn power_item(name: &str) -> PlanItem {
    PlanItem {
        change: Change::Power,
        path: None,
        to: None,
        group: "Power".into(),
        bytes: 0,
        modified: None,
        detail: Some(name.into()),
    }
}

impl Module for Power {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "power",
            name: "Power and apps",
            summary: "Shut down, restart, close everything (VPNs last), a shutdown timer and free up memory.",
            on_by_default: true,
            phase: 5,
        }
    }

    fn actions(&self) -> &'static [ActionInfo] {
        ACTIONS
    }

    /// These start on: a shortcut only opens the confirmation box, so nothing happens
    /// without a yes.
    fn ready_made(&self) -> Vec<Recipe> {
        READY_MADE
            .iter()
            .map(|&(id, name, kind, keys)| Recipe {
                enabled: true,
                ..Recipe::ready_made(
                    id,
                    name,
                    Trigger::Shortcut {
                        keys: keys.into(),
                        dont_ask: false,
                    },
                    Step::new(kind),
                )
            })
            .collect()
    }

    fn check_step(&self, step: &Step) -> Result<(), String> {
        match step.kind.as_str() {
            "shutDown" | "restart" | "signOut" => settings::<PowerOff>(step).map(|_| ()),
            "closeEverything" => settings::<Everything>(step).map(|_| ()),
            "closeApps" => {
                if settings::<CloseApps>(step)?
                    .apps
                    .iter()
                    .all(|app| app.trim().is_empty())
                {
                    return Err("Pick at least one app to close.".into());
                }
                Ok(())
            }
            _ => settings::<NoSettings>(step).map(|_| ()),
        }
    }

    /// Before a shut down, restart or sign out: close everything, so apps can save and
    /// VPNs disconnect cleanly, then clear the Temp folder, which has fewer files in use
    /// once apps are closed. Each follows its tick in the confirmation box.
    fn lead_ins(&self, step: &Step) -> Vec<LeadIn> {
        if !matches!(step.kind.as_str(), "shutDown" | "restart" | "signOut") {
            return Vec::new();
        }
        let Ok(ticks) = settings::<PowerOff>(step) else {
            return Vec::new();
        };
        let mut steps = Vec::new();
        if ticks.close_everything_first {
            // If the user cancels it, because an app has unsaved work, the PC stays on.
            steps.push(LeadIn {
                step: Step::new("closeEverything"),
                must_finish: true,
            });
        }
        if ticks.clean_up_first {
            steps.push(LeadIn {
                step: Step::with_settings("clearTemp", json!({ "olderThanDays": 2 })),
                must_finish: false,
            });
        }
        steps
    }

    fn suggestions(&self, kind: &str, setting: &str) -> Vec<String> {
        if (kind, setting) != ("closeApps", "apps") {
            return Vec::new();
        }
        let mut open: Vec<String> = self.pc.open_apps().into_iter().map(|app| app.exe).collect();
        open.sort();
        open.dedup();
        open
    }

    fn plan(&self, step: &Step, cx: &WorkContext<'_>) -> Result<StepPlan, String> {
        let pc = self.pc.as_ref();
        let one = |name: &str| StepPlan {
            items: vec![power_item(name)],
            ..StepPlan::default()
        };
        match step.kind.as_str() {
            "shutDown" => Ok(one("Shut down")),
            "restart" => Ok(one("Restart")),
            "signOut" => Ok(one("Sign out")),
            "sleep" => Ok(one("Sleep")),
            "lock" => Ok(one("Lock")),
            "hibernate" if pc.can_hibernate() => Ok(one("Hibernate")),
            "hibernate" => Err(
                "Hibernate is turned off on this PC. Use Sleep, or turn it on by running \
                 powercfg /hibernate on in a terminal opened as administrator."
                    .into(),
            ),
            "closeEverything" => Ok(close::plan_everything(pc, &settings(step)?, cx.apps)),
            "closeApps" => Ok(close::plan_apps(pc, &settings::<CloseApps>(step)?.apps, cx.apps)),
            other => Err(format!("Power and apps has no action called \"{other}\".")),
        }
    }

    fn act(
        &self,
        step: &Step,
        items: &[PlanItem],
        cx: &WorkContext<'_>,
        report: &mut dyn FnMut(usize, ItemOutcome),
    ) -> Result<(), String> {
        let pc = self.pc.as_ref();
        if matches!(step.kind.as_str(), "closeEverything" | "closeApps") {
            return close::act(pc, items, cx, report);
        }
        if items.is_empty() || cx.stop.is_stopped() {
            return Ok(());
        }
        // Apps closed and files cleaned: one last moment to change your mind.
        let ends_session = matches!(step.kind.as_str(), "shutDown" | "restart" | "signOut");
        if ends_session && !cx.prompt.last_chance(items[0].detail.as_deref().unwrap_or("Shut down")) {
            report(0, ItemOutcome::Skipped("You cancelled it.".into()));
            cx.stop.stop();
            return Ok(());
        }
        let (done, words) = match step.kind.as_str() {
            "shutDown" => (pc.power_off(Off::ShutDown), "shut down"),
            "restart" => (pc.power_off(Off::Restart), "restart"),
            "signOut" => (pc.power_off(Off::SignOut), "sign out"),
            "sleep" => (pc.suspend(false), "go to sleep"),
            "hibernate" => (pc.suspend(true), "hibernate"),
            "lock" => (pc.lock(), "lock"),
            other => return Err(format!("Power and apps has no action called \"{other}\".")),
        };
        match done {
            Ok(()) => report(0, ItemOutcome::Done { freed: 0 }),
            Err(error) => report(0, ItemOutcome::Failed(format!("Windows wouldn't {words}: {error}"))),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
