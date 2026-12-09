//! Power and apps: shut down, restart, sleep, close everything, the shutdown timer and
//! free up memory. Feature list section 1.4. Works from phase 5.

use handyman_module::{ActionInfo, Guard, Module, ModuleInfo, settings};
use handyman_tasks::Step;
use serde::Deserialize;

pub struct Power;

const ACTIONS: &[ActionInfo] = &[
    ActionInfo::new("shutDown", "Shut down", Guard::Confirm),
    ActionInfo::new("restart", "Restart", Guard::Confirm),
    ActionInfo::new("signOut", "Sign out", Guard::Confirm),
    ActionInfo::new("sleep", "Sleep", Guard::None),
    ActionInfo::new("hibernate", "Hibernate", Guard::None),
    ActionInfo::new("lock", "Lock", Guard::None),
    ActionInfo::new("closeEverything", "Close everything", Guard::Confirm),
    ActionInfo::new("shutdownTimer", "Shutdown timer", Guard::Confirm),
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

/// "In N minutes" or "at 23:30": exactly one of the two.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Timer {
    pub minutes: Option<u32>,
    pub at: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CloseApps {
    /// Program names, such as "slack.exe".
    pub apps: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoSettings {}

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

    fn check_step(&self, step: &Step) -> Result<(), String> {
        match step.kind.as_str() {
            "shutDown" | "restart" | "signOut" => settings::<PowerOff>(step).map(|_| ()),
            "shutdownTimer" => match settings::<Timer>(step)? {
                Timer { minutes: Some(0), .. } => Err("The timer needs at least 1 minute.".into()),
                Timer {
                    minutes: Some(_),
                    at: None,
                }
                | Timer {
                    minutes: None,
                    at: Some(_),
                } => Ok(()),
                _ => Err("Set the timer either in minutes or for a time, not both.".into()),
            },
            "closeApps" => {
                if settings::<CloseApps>(step)?.apps.is_empty() {
                    return Err("Pick at least one app to close.".into());
                }
                Ok(())
            }
            _ => settings::<NoSettings>(step).map(|_| ()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(json: &str) -> Result<(), String> {
        Power.check_step(&serde_json::from_str(json).unwrap())
    }

    #[test]
    fn shut_down_ticks_default_to_on() {
        let step: Step = serde_json::from_str(r#"{"type":"shutDown"}"#).unwrap();
        let ticks: PowerOff = settings(&step).unwrap();
        assert!(ticks.clean_up_first && ticks.close_everything_first);
    }

    #[test]
    fn timer_needs_exactly_one_of_minutes_or_time() {
        assert!(check(r#"{"type":"shutdownTimer","minutes":30}"#).is_ok());
        assert!(check(r#"{"type":"shutdownTimer","at":"23:30"}"#).is_ok());
        assert!(check(r#"{"type":"shutdownTimer"}"#).is_err());
        assert!(check(r#"{"type":"shutdownTimer","minutes":30,"at":"23:30"}"#).is_err());
        assert!(check(r#"{"type":"shutdownTimer","minutes":0}"#).is_err());
    }

    #[test]
    fn close_apps_needs_an_app() {
        assert!(check(r#"{"type":"closeApps","apps":[]}"#).is_err());
        assert!(check(r#"{"type":"closeApps","apps":["slack.exe"]}"#).is_ok());
    }
}
