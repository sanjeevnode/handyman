//! Organising: sorting Downloads, the Desktop, screenshots and any folder you pick.
//! Feature list section 1.3. Works from phase 4.

use handyman_module::{ActionInfo, Guard, Module, ModuleInfo, settings};
use handyman_tasks::Step;
use serde::Deserialize;

pub struct Organising;

const ACTIONS: &[ActionInfo] = &[
    ActionInfo::new("organiseDownloads", "Organise Downloads", Guard::Preview),
    ActionInfo::new("organiseDesktop", "Organise Desktop", Guard::Preview).later(),
    ActionInfo::new("sortScreenshotsByMonth", "Sort screenshots by month", Guard::Preview).later(),
    ActionInfo::new("organiseFolder", "Organise a folder you pick", Guard::Preview).later(),
];

/// The folders new files are sorted into.
pub const SORT_FOLDERS: &[&str] = &[
    "Images",
    "Documents",
    "Archives",
    "Installers",
    "Videos",
    "Audio",
    "Code",
];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FolderRules {
    pub folder: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoSettings {}

impl Module for Organising {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "organising",
            name: "Organising",
            summary: "Sorts new files into folders by type, and can undo every move.",
            on_by_default: true,
            phase: 4,
        }
    }

    fn actions(&self) -> &'static [ActionInfo] {
        ACTIONS
    }

    fn check_step(&self, step: &Step) -> Result<(), String> {
        if step.kind == "organiseFolder" {
            let rules: FolderRules = settings(step)?;
            if rules.folder.trim().is_empty() {
                return Err("Pick the folder to organise.".into());
            }
            return Ok(());
        }
        settings::<NoSettings>(step).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(json: &str) -> Result<(), String> {
        Organising.check_step(&serde_json::from_str(json).unwrap())
    }

    #[test]
    fn downloads_need_no_settings() {
        assert!(check(r#"{"type":"organiseDownloads"}"#).is_ok());
        assert!(check(r#"{"type":"organiseDownloads","folder":"C:\\x"}"#).is_err());
    }

    #[test]
    fn a_picked_folder_is_required() {
        assert!(check(r#"{"type":"organiseFolder","folder":""}"#).is_err());
        assert!(check(r#"{"type":"organiseFolder","folder":"D:\\Scans"}"#).is_ok());
    }
}
