//! Saving tasks, turning modules on and off, and the never-touch list.

use std::path::{Path, PathBuf};

use handyman_module::{NeverTouch, Registry};
use handyman_safety::same_path;
use handyman_store::{Store, StoreError, TaskRow, Timestamp};
use handyman_tasks::Recipe;

use crate::{EngineError, Result};

fn module_key(id: &str) -> String {
    format!("module.{id}.on")
}

/// Whether a module is on: the user's choice, or the module's default. Unknown ids are off.
pub fn module_is_on(store: &Store, registry: &Registry, id: &str) -> std::result::Result<bool, StoreError> {
    let Some(module) = registry.get(id) else {
        return Ok(false);
    };
    Ok(match store.setting(&module_key(id))? {
        Some(value) => value == "true",
        None => module.info().on_by_default,
    })
}

/// The ids of the modules that are on.
pub fn modules_on(store: &Store, registry: &Registry) -> std::result::Result<Vec<&'static str>, StoreError> {
    let mut on = Vec::new();
    for module in registry.modules() {
        let id = module.info().id;
        if module_is_on(store, registry, id)? {
            on.push(id);
        }
    }
    Ok(on)
}

/// Turns a module on or off.
pub fn set_module_on(store: &Store, id: &str, on: bool) -> std::result::Result<(), StoreError> {
    store.set_setting(&module_key(id), if on { "true" } else { "false" })
}

const NEVER_TOUCH: &str = "safety.neverTouch";

/// The user's never-touch list: folders and files Handyman never deletes or moves.
///
/// A saved list that can't be read is an error, not an empty list: running as if it were
/// empty would touch what the user asked to protect, and saving over it would lose it.
pub fn never_touch_list(store: &Store) -> Result<Vec<PathBuf>> {
    match store.setting(NEVER_TOUCH)? {
        None => Ok(Vec::new()),
        Some(json) => serde_json::from_str(&json).map_err(|_| {
            EngineError::Plan(
                "Handyman can't read your Never touch list, so nothing runs until it is fixed. \
                 Remove and add the folders again in Settings."
                    .into(),
            )
        }),
    }
}

/// Adds a path to the never-touch list. Does nothing if it is already there.
pub fn add_never_touch(store: &Store, path: &Path) -> Result<Vec<PathBuf>> {
    if !path.is_absolute() {
        return Err(EngineError::Plan(format!(
            "\"{}\" needs to be a full path, such as D:\\Photos.",
            path.display()
        )));
    }
    let mut list = never_touch_list(store)?;
    if !list.iter().any(|known| same_path(known, path)) {
        list.push(path.to_path_buf());
        list.sort();
        save_never_touch(store, &list)?;
    }
    Ok(list)
}

/// Takes a path off the never-touch list.
pub fn remove_never_touch(store: &Store, path: &Path) -> Result<Vec<PathBuf>> {
    let mut list = never_touch_list(store)?;
    list.retain(|known| !same_path(known, path));
    save_never_touch(store, &list)?;
    Ok(list)
}

fn save_never_touch(store: &Store, list: &[PathBuf]) -> std::result::Result<(), StoreError> {
    let json = serde_json::to_string(list).expect("paths always serialize");
    store.set_setting(NEVER_TOUCH, &json)
}

/// The never-touch rules for this PC: Windows' own folders, the user folder and its main
/// folders, and the user's list.
pub fn never_touch_rules(store: &Store) -> Result<NeverTouch> {
    Ok(NeverTouch::this_pc(&never_touch_list(store)?))
}

/// Checks a recipe and saves it, as a new task (`id` None) or over an existing one.
///
/// A step's settings must be right even if its module is off, so turning the module on
/// later just works. When the steps change, the preview approval is cleared, so the
/// next run shows the preview again.
pub fn save_task(
    store: &Store,
    registry: &Registry,
    id: Option<i64>,
    recipe: &Recipe,
    now: Timestamp,
) -> Result<TaskRow> {
    recipe.check().map_err(EngineError::Invalid)?;
    registry.check_recipe(recipe, |_| true)?;
    let json = recipe.to_json()?;
    let id = match id {
        None => store.add_task(recipe.name.trim(), recipe.enabled, &json, now)?,
        Some(id) => {
            let old = store.task(id)?.ok_or(EngineError::NoTask(id))?;
            let old_steps = Recipe::from_json(&old.recipe).ok().map(|old| old.steps);
            store.update_task(id, recipe.name.trim(), recipe.enabled, &json, now)?;
            if old_steps.as_ref() != Some(&recipe.steps) {
                store.clear_preview_approval(id)?;
            }
            id
        }
    };
    store.task(id)?.ok_or(EngineError::NoTask(id))
}

/// Turns a task on or off, keeping the recipe's own `enabled` in step.
pub fn set_task_enabled(store: &Store, id: i64, enabled: bool, now: Timestamp) -> Result<TaskRow> {
    let task = store.task(id)?.ok_or(EngineError::NoTask(id))?;
    let mut recipe = Recipe::from_json(&task.recipe)?;
    recipe.enabled = enabled;
    store.update_task(id, &task.name, enabled, &recipe.to_json()?, now)?;
    store.task(id)?.ok_or(EngineError::NoTask(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

    #[test]
    fn changing_the_steps_clears_the_preview_approval() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        let mut recipe = delete_files_recipe("C:\\a");
        let task = save_task(&store, &registry, None, &recipe, now()).unwrap();
        store.approve_preview(task.id, now()).unwrap();

        recipe.name = "Renamed".into();
        let task = save_task(&store, &registry, Some(task.id), &recipe, now()).unwrap();
        assert!(task.preview_approved_at.is_some(), "a new name keeps the approval");

        let recipe = delete_files_recipe("C:\\b");
        let task = save_task(&store, &registry, Some(task.id), &recipe, now()).unwrap();
        assert_eq!(task.preview_approved_at, None, "new steps need a new preview");
        assert_eq!(task.name, "Delete files");
    }

    #[test]
    fn refuses_bad_step_settings_even_when_the_module_is_off() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        set_module_on(&store, "files", false).unwrap();
        let mut recipe = delete_files_recipe("C:\\a");
        recipe.steps[0].params.remove("folder");
        assert!(matches!(
            save_task(&store, &registry, None, &recipe, now()),
            Err(EngineError::Step(_))
        ));
    }

    #[test]
    fn an_incomplete_task_says_what_to_fix() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        let mut recipe = delete_files_recipe("C:\\a");
        recipe.name = "  ".into();
        let error = save_task(&store, &registry, None, &recipe, now()).unwrap_err();
        assert!(error.to_string().starts_with("Check the task: "), "{error}");
    }

    #[test]
    fn turning_a_task_off_updates_the_recipe_too() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        let task = save_task(&store, &registry, None, &delete_files_recipe("C:\\a"), now()).unwrap();
        let task = set_task_enabled(&store, task.id, false, now()).unwrap();
        assert!(!task.enabled);
        assert!(!Recipe::from_json(&task.recipe).unwrap().enabled);
    }

    #[test]
    fn the_never_touch_list_is_kept_in_settings() {
        let (store, _registry, dir) = setup();
        let store = store.into_inner().unwrap();
        let photos = dir.path().join("Photos");
        assert!(never_touch_list(&store).unwrap().is_empty());
        add_never_touch(&store, &photos).unwrap();
        add_never_touch(&store, &photos).unwrap();
        assert_eq!(never_touch_list(&store).unwrap(), std::slice::from_ref(&photos));
        assert!(never_touch_rules(&store).unwrap().check(&photos.join("a.jpg")).is_err());
        assert!(add_never_touch(&store, Path::new("relative")).is_err());
        remove_never_touch(&store, &photos).unwrap();
        assert!(never_touch_list(&store).unwrap().is_empty());
    }

    #[test]
    fn a_never_touch_list_that_cant_be_read_stops_runs() {
        let (store, _registry, dir) = setup();
        let store = store.into_inner().unwrap();
        store.set_setting(NEVER_TOUCH, "not json").unwrap();
        assert!(never_touch_rules(&store).is_err());
        assert!(add_never_touch(&store, &dir.path().join("Photos")).is_err());
        assert_eq!(store.setting(NEVER_TOUCH).unwrap().as_deref(), Some("not json"));
    }

    #[test]
    fn modules_use_their_default_until_changed() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        assert_eq!(modules_on(&store, &registry).unwrap(), ["files", "power"]);
        set_module_on(&store, "power", false).unwrap();
        assert_eq!(modules_on(&store, &registry).unwrap(), ["files"]);
        assert!(!module_is_on(&store, &registry, "nope").unwrap());
    }
}
