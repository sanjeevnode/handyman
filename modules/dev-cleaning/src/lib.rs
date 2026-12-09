//! Developer cleaning: project build folders, Gradle and package manager caches.
//! Feature list section 1.2. Works from phase 3.

use handyman_module::{ActionInfo, Guard, Module, ModuleInfo, settings};
use handyman_tasks::Step;
use serde::Deserialize;

pub struct DevCleaning;

const ACTIONS: &[ActionInfo] = &[
    ActionInfo::new("cleanProjectFolders", "Clean project build folders", Guard::Preview),
    ActionInfo::new("gradleCleanup", "Gradle cleanup", Guard::Preview).later(),
    ActionInfo::new("clearPackageCaches", "Clear package manager caches", Guard::Preview).later(),
];

/// Project types Handyman recognises, from the task library.
pub const PROJECT_TYPES: &[&str] = &["node", "flutter", "android", "rust", "python", "dotnet", "maven"];

/// Package managers whose caches it can clear, each with its own switch.
pub const PACKAGE_TOOLS: &[&str] = &["npm", "pnpm", "yarn", "pip", "dart", "cargo", "nuget"];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectFolders {
    /// Where your code lives, such as "D:\\Projects".
    pub roots: Vec<String>,
    /// Which kinds of project. Empty means all of them.
    #[serde(default)]
    pub project_types: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageCaches {
    pub tools: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoSettings {}

fn unknown<'a>(given: &'a [String], known: &[&str]) -> Option<&'a String> {
    given.iter().find(|item| !known.contains(&item.as_str()))
}

impl Module for DevCleaning {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "dev-cleaning",
            name: "Developer cleaning",
            summary: "Deletes build folders in projects you haven't touched for a while, and clears developer caches.",
            on_by_default: true,
            phase: 3,
        }
    }

    fn actions(&self) -> &'static [ActionInfo] {
        ACTIONS
    }

    fn check_step(&self, step: &Step) -> Result<(), String> {
        match step.kind.as_str() {
            "cleanProjectFolders" => {
                let folders: ProjectFolders = settings(step)?;
                if folders.roots.is_empty() {
                    return Err("Pick at least one folder where your projects are.".into());
                }
                match unknown(&folders.project_types, PROJECT_TYPES) {
                    Some(kind) => Err(format!("Handyman doesn't know \"{kind}\" projects.")),
                    None => Ok(()),
                }
            }
            "clearPackageCaches" => {
                let caches: PackageCaches = settings(step)?;
                if caches.tools.is_empty() {
                    return Err("Turn on at least one package manager.".into());
                }
                match unknown(&caches.tools, PACKAGE_TOOLS) {
                    Some(tool) => Err(format!("Handyman can't clear the cache of \"{tool}\".")),
                    None => Ok(()),
                }
            }
            _ => settings::<NoSettings>(step).map(|_| ()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(json: &str) -> Result<(), String> {
        DevCleaning.check_step(&serde_json::from_str(json).unwrap())
    }

    #[test]
    fn project_folders_need_a_root_and_known_types() {
        assert!(check(r#"{"type":"cleanProjectFolders","roots":["D:\\code"],"projectTypes":["node"]}"#).is_ok());
        assert!(check(r#"{"type":"cleanProjectFolders","roots":[]}"#).is_err());
        assert!(check(r#"{"type":"cleanProjectFolders","roots":["D:\\code"],"projectTypes":["cobol"]}"#).is_err());
    }

    #[test]
    fn package_caches_need_known_tools() {
        assert!(check(r#"{"type":"clearPackageCaches","tools":["npm","cargo"]}"#).is_ok());
        assert!(check(r#"{"type":"clearPackageCaches","tools":["brew"]}"#).is_err());
    }
}
