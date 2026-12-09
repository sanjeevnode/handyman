//! Cleaning: Temp folders, the Recycle Bin, old screenshots and old Downloads.
//! Feature list section 1.1. Works from phase 2.

use handyman_module::{ActionInfo, Guard, Module, ModuleInfo, settings};
use handyman_tasks::Step;
use serde::Deserialize;

pub struct Cleaning;

const ACTIONS: &[ActionInfo] = &[
    ActionInfo::new("clearTemp", "Clear Temp folder", Guard::Preview),
    ActionInfo::new("clearWindowsTemp", "Clear Windows Temp folder", Guard::Preview)
        .later()
        .admin(),
    ActionInfo::new("emptyRecycleBin", "Empty Recycle Bin", Guard::Preview),
    ActionInfo::new("clearOldScreenshots", "Clear old screenshots", Guard::Preview),
    ActionInfo::new("clearOldDownloads", "Clear old Downloads", Guard::Preview),
];

/// Settings shared by the "older than N days" actions.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OlderThan {
    pub older_than_days: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OldDownloads {
    pub older_than_days: Option<u32>,
    /// Which kinds of file, such as "installers" or "zip". Required: Handyman never guesses.
    pub types: Vec<String>,
}

/// The defaults from the feature list.
pub fn default_days(kind: &str) -> u32 {
    match kind {
        "clearTemp" | "clearWindowsTemp" => 2,
        "clearOldDownloads" => 90,
        _ => 30,
    }
}

impl Module for Cleaning {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "cleaning",
            name: "Cleaning",
            summary: "Clears Temp folders, old screenshots and old Downloads, and empties the Recycle Bin.",
            on_by_default: true,
            phase: 2,
        }
    }

    fn actions(&self) -> &'static [ActionInfo] {
        ACTIONS
    }

    fn check_step(&self, step: &Step) -> Result<(), String> {
        let days = if step.kind == "clearOldDownloads" {
            let downloads: OldDownloads = settings(step)?;
            if downloads.types.is_empty() {
                return Err("Pick at least one kind of file to clear from Downloads.".into());
            }
            downloads.older_than_days
        } else {
            settings::<OlderThan>(step)?.older_than_days
        };
        match days {
            Some(0) => Err("\"Older than\" needs to be at least 1 day.".into()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(json: &str) -> Result<(), String> {
        Cleaning.check_step(&serde_json::from_str(json).unwrap())
    }

    #[test]
    fn days_are_optional_but_not_zero() {
        assert!(check(r#"{"type":"clearTemp"}"#).is_ok());
        assert!(check(r#"{"type":"emptyRecycleBin","olderThanDays":30}"#).is_ok());
        assert!(check(r#"{"type":"emptyRecycleBin","olderThanDays":0}"#).is_err());
    }

    #[test]
    fn downloads_need_file_types() {
        assert!(check(r#"{"type":"clearOldDownloads","types":[]}"#).is_err());
        assert!(check(r#"{"type":"clearOldDownloads","types":["installers","zip"]}"#).is_ok());
    }

    #[test]
    fn typos_are_caught() {
        assert!(check(r#"{"type":"clearTemp","olderThan":2}"#).is_err());
    }
}
