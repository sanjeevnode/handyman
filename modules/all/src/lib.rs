//! The list of modules in this build. To add a module (My Day, say), make its crate under
//! `modules/`, implement `handyman_module::Module`, and add one line to [`all`].

use handyman_module::{Module, Registry};

/// A job a copy of Handyman started as administrator does, such as clearing Windows Temp.
pub use handyman_mod_cleaning::admin_job;

/// Every module, in the order they appear in Settings.
pub fn all() -> Vec<Box<dyn Module>> {
    vec![
        Box::new(handyman_mod_cleaning::Cleaning::new()),
        Box::new(handyman_mod_dev_cleaning::DevCleaning::new()),
        Box::new(handyman_mod_organising::Organising::new()),
        Box::new(handyman_mod_power::Power::new()),
        Box::new(handyman_mod_shortcuts::Shortcuts),
        Box::new(handyman_mod_ssh::Ssh),
        Box::new(handyman_mod_custom::Custom),
    ]
}

/// The registry of every module. The tests below make sure this never fails.
pub fn registry() -> Registry {
    Registry::new(all()).expect("no two modules claim the same id or action")
}

#[cfg(test)]
mod tests {
    use super::*;
    use handyman_mod_shortcuts::{DEFAULTS, Target};
    use handyman_module::StepError;
    use handyman_tasks::Recipe;

    #[test]
    fn the_registry_builds() {
        assert_eq!(registry().modules().count(), 7);
    }

    #[test]
    fn ids_and_action_types_follow_the_naming_rules() {
        for module in registry().modules() {
            let id = module.info().id;
            assert!(id.chars().all(|c| c.is_ascii_lowercase() || c == '-'), "module id {id}");
            for action in module.actions() {
                let kind = action.kind;
                assert!(
                    kind.chars().next().is_some_and(|c| c.is_ascii_lowercase()),
                    "action {kind}"
                );
                assert!(kind.chars().all(|c| c.is_ascii_alphanumeric()), "action {kind}");
            }
        }
    }

    #[test]
    fn every_shortcut_starts_a_ready_made_task_with_those_keys() {
        let made = registry().ready_made();
        for (keys, target) in DEFAULTS {
            if let Target::Task(id) = target {
                let task = made
                    .iter()
                    .find(|recipe| recipe.builtin.as_deref() == Some(*id))
                    .unwrap_or_else(|| panic!("{keys} starts {id}, which no module makes"));
                assert_eq!(task.shortcut(), handyman_tasks::Keys::parse(keys).ok(), "{id}");
            }
        }
    }

    #[test]
    fn the_architecture_doc_example_is_valid() {
        let example = r#"{
              "format": 1,
              "name": "Clean old node_modules",
              "when": [{ "type": "schedule", "repeat": "weekly", "days": ["sun"], "time": "21:00" }],
              "if":   [{ "type": "projectNotChangedFor", "days": 14 }],
              "do":   [{ "type": "cleanProjectFolders", "roots": ["D:\\code"], "projectTypes": ["node"] }]
            }"#;
        // Folders must be full paths, and D:\code is only one on Windows.
        let example = if cfg!(windows) {
            example.to_string()
        } else {
            example.replace(r"D:\\code", "/code")
        };
        let recipe = Recipe::from_json(&example).unwrap();
        let registry = registry();
        assert_eq!(registry.check_recipe(&recipe, |_| true), Ok(()));
        assert_eq!(
            registry.owner_of("cleanProjectFolders").map(|m| m.info().id),
            Some("dev-cleaning")
        );
        assert!(matches!(
            registry.check_recipe(&recipe, |id| id != "dev-cleaning"),
            Err(StepError::ModuleOff { .. })
        ));
    }
}
