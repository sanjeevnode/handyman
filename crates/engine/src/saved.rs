//! Saving tasks, turning modules on and off, and the never-touch list.

use std::path::{Path, PathBuf};

use handyman_module::{AppLists, Guard, NeverTouch, OwnFiles, Registry};
use handyman_safety::same_path;
use handyman_store::{Store, StoreError, TaskRow, Timestamp};
use handyman_tasks::{Keys, Recipe, RecipeError, Trigger};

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

/// Where the user's app lists are kept.
const APP_LISTS: &str = "apps.lists";

/// Where the choice for the user's own files is kept.
const OWN_FILES: &str = "files.own";

/// The user's choices from Settings that change how tasks work, read fresh for each run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    pub apps: AppLists,
    pub own_files: OwnFiles,
}

/// The user's choices, as saved.
pub fn choices(store: &Store) -> Result<Choices> {
    Ok(Choices {
        apps: app_lists(store)?,
        own_files: own_files(store)?,
    })
}

/// What happens to the user's own files when a task clears them: the Recycle Bin unless
/// the user chose otherwise.
pub fn own_files(store: &Store) -> Result<OwnFiles> {
    Ok(store
        .setting(OWN_FILES)?
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default())
}

pub fn set_own_files(store: &Store, choice: OwnFiles) -> Result<()> {
    let json = serde_json::to_string(&choice).expect("a choice always serializes");
    Ok(store.set_setting(OWN_FILES, &json)?)
}

/// The user's app lists: what Close everything never closes, and what else it closes.
pub fn app_lists(store: &Store) -> Result<AppLists> {
    Ok(store
        .setting(APP_LISTS)?
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default())
}

/// Saves the user's app lists, tidied: names trimmed and lowercased, each once, in order.
pub fn set_app_lists(store: &Store, lists: &AppLists) -> Result<AppLists> {
    let tidy = |names: &[String]| {
        let mut names: Vec<String> = names
            .iter()
            .map(|name| name.trim().to_lowercase())
            .filter(|name| !name.is_empty())
            .collect();
        names.sort();
        names.dedup();
        names
    };
    let lists = AppLists {
        never_close: tidy(&lists.never_close),
        also_close: tidy(&lists.also_close),
    };
    store.set_setting(
        APP_LISTS,
        &serde_json::to_string(&lists).expect("lists always serialize"),
    )?;
    Ok(lists)
}

/// The never-touch rules for this PC: Windows' own folders, the user folder and its main
/// folders, the user's list, and what the user put back with Undo.
pub fn never_touch_rules(store: &Store) -> Result<NeverTouch> {
    let rules = NeverTouch::this_pc(&never_touch_list(store)?);
    Ok(store.put_back_paths()?.into_iter().fold(rules, NeverTouch::put_back))
}

/// Checks a recipe and saves it, as a new task (`id` None) or over an existing one.
///
/// A step's settings must be right even if its module is off, so turning the module on
/// later just works. When the steps change, the preview approval is cleared, so the
/// next run shows the preview again. A shortcut set not to ask asks again when its keys
/// change or the steps that ask do (see [`asks_again`]).
pub fn save_task(
    store: &Store,
    registry: &Registry,
    id: Option<i64>,
    recipe: &Recipe,
    now: Timestamp,
) -> Result<TaskRow> {
    let mut recipe = with_tidy_shortcut(recipe);
    let old = match id {
        Some(id) => Some(store.task(id)?.ok_or(EngineError::NoTask(id))?),
        None => None,
    };
    let old_recipe = old.as_ref().and_then(|old| Recipe::from_json(&old.recipe).ok());
    if asks_again(registry, old_recipe.as_ref(), &recipe) {
        for trigger in &mut recipe.when {
            if let Trigger::Shortcut { dont_ask, .. } = trigger {
                *dont_ask = false;
            }
        }
    }
    let recipe = &recipe;
    recipe.check().map_err(|error| match error {
        RecipeError::BadShortcut(why) => EngineError::Plan(why),
        error => EngineError::Invalid(error),
    })?;
    if let Some(keys) = recipe.shortcut()
        && let Some(other) = shortcut_tasks(store, false)?
            .into_iter()
            .find(|other| other.keys == keys && Some(other.task_id) != id)
    {
        return Err(EngineError::Plan(format!(
            "{keys} already runs \"{}\". Pick other keys.",
            other.name
        )));
    }
    registry.check_recipe(recipe, |_| true)?;
    let json = recipe.to_json()?;
    let id = match id {
        None => store.add_task(recipe.name.trim(), recipe.enabled, &json, now)?,
        Some(id) => {
            store.update_task(id, recipe.name.trim(), recipe.enabled, &json, now)?;
            if old_recipe.map(|old| old.steps).as_ref() != Some(&recipe.steps) {
                store.clear_preview_approval(id)?;
            }
            id
        }
    };
    store.task(id)?.ok_or(EngineError::NoTask(id))
}

/// Whether a shortcut set to run without asking must ask again. The user said yes to
/// those keys running those steps, so it asks again when the task no longer has a step
/// that asks, when the keys change, or when a step that asks is added or taken away: a
/// task that closed apps without asking doesn't then restart the PC without asking.
/// Changing a step's settings, as the confirmation box's ticks do, keeps it.
fn asks_again(registry: &Registry, old: Option<&Recipe>, new: &Recipe) -> bool {
    if !new.shortcut_dont_ask() {
        return false;
    }
    if !needs_yes(registry, new) {
        return true;
    }
    let Some(old) = old else { return false };
    let asking = |recipe: &Recipe| {
        let mut kinds: Vec<String> = recipe
            .steps
            .iter()
            .filter(|step| {
                registry
                    .action(&step.kind)
                    .is_some_and(|action| action.guard == Guard::Confirm)
            })
            .map(|step| step.kind.clone())
            .collect();
        kinds.sort_unstable();
        kinds.dedup();
        kinds
    };
    // Compared as keys, so the same keys written another way ("Alt+Ctrl+T") are the same.
    let keys_changed = old.shortcut().is_some_and(|keys| Some(keys) != new.shortcut());
    keys_changed || asking(old) != asking(new)
}

/// Makes a copy of a task, named "… (copy)". The copy starts off, so it doesn't run twice
/// beside the original, and without the original's shortcut, since two tasks can't share
/// keys. A copy of a ready-made task is the user's own, with steps they can change.
pub fn duplicate_task(store: &Store, registry: &Registry, id: i64, now: Timestamp) -> Result<TaskRow> {
    let task = store.task(id)?.ok_or(EngineError::NoTask(id))?;
    let mut recipe = Recipe::from_json(&task.recipe)?;
    recipe.name = copy_name(store, &task.name)?;
    recipe.enabled = false;
    recipe.builtin = None;
    recipe
        .when
        .retain(|trigger| !matches!(trigger, Trigger::Shortcut { .. }));
    if recipe.when.is_empty() {
        recipe.when.push(Trigger::Button);
    }
    save_task(store, registry, None, &recipe, now)
}

/// "Name (copy)", or "Name (copy 2)" and on when that is taken.
fn copy_name(store: &Store, name: &str) -> Result<String> {
    let taken: Vec<String> = store
        .tasks()?
        .into_iter()
        .map(|task| task.name.to_lowercase())
        .collect();
    let free = |candidate: &String| !taken.contains(&candidate.to_lowercase());
    let first = format!("{} (copy)", name.trim());
    if free(&first) {
        return Ok(first);
    }
    Ok((2..)
        .map(|n| format!("{} (copy {n})", name.trim()))
        .find(free)
        .expect("some number is free"))
}

/// The recipe with its shortcut written the one way Handyman writes it ("Ctrl+Alt+K"),
/// so the same keys typed two ways are seen as the same.
fn with_tidy_shortcut(recipe: &Recipe) -> Recipe {
    let mut recipe = recipe.clone();
    for trigger in &mut recipe.when {
        if let Trigger::Shortcut { keys, .. } = trigger
            && let Ok(tidy) = Keys::parse(keys)
        {
            *keys = tidy.to_string();
        }
    }
    recipe
}

/// A task that runs on a keyboard shortcut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutTask {
    pub task_id: i64,
    pub name: String,
    pub keys: Keys,
    /// The keys run it without the confirmation box.
    pub dont_ask: bool,
}

/// The tasks with a keyboard shortcut: only those that are on, or all of them.
pub fn shortcut_tasks(store: &Store, only_on: bool) -> Result<Vec<ShortcutTask>> {
    Ok(store
        .tasks()?
        .into_iter()
        .filter(|task| task.enabled || !only_on)
        .filter_map(|task| {
            let recipe = Recipe::from_json(&task.recipe).ok()?;
            Some(ShortcutTask {
                task_id: task.id,
                name: task.name,
                keys: recipe.shortcut()?,
                dont_ask: recipe.shortcut_dont_ask(),
            })
        })
        .collect())
}

/// Whether the task asks for a yes before it runs: it shuts down, restarts, signs out or
/// closes apps. Only these can run from their keys without asking.
pub fn needs_yes(registry: &Registry, recipe: &Recipe) -> bool {
    recipe.steps.iter().any(|step| {
        registry
            .action(&step.kind)
            .is_some_and(|action| action.guard == Guard::Confirm)
    })
}

/// Lets a task's keyboard shortcut run it without the confirmation box, or makes it ask
/// again. Only for a task that asks: deleting files never skips its checks this way.
pub fn set_shortcut_dont_ask(
    store: &Store,
    registry: &Registry,
    id: i64,
    dont_ask: bool,
    now: Timestamp,
) -> Result<TaskRow> {
    let task = store.task(id)?.ok_or(EngineError::NoTask(id))?;
    let mut recipe = Recipe::from_json(&task.recipe)?;
    if dont_ask && !needs_yes(registry, &recipe) {
        return Err(EngineError::Plan(format!(
            "{} doesn't ask before it runs, so there's nothing to turn off.",
            task.name
        )));
    }
    let mut found = false;
    for trigger in &mut recipe.when {
        if let Trigger::Shortcut { dont_ask: flag, .. } = trigger {
            *flag = dont_ask;
            found = true;
        }
    }
    if !found {
        return Err(EngineError::Plan(format!("{} has no keyboard shortcut.", task.name)));
    }
    save_task(store, registry, Some(id), &recipe, now)
}

/// A task that runs when a new file arrives in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewFileTask {
    pub task_id: i64,
    /// The folders it watches, as written (they can hold %VARS%).
    pub folders: Vec<String>,
}

/// The tasks that are on and run when a new file arrives in a folder. Tasks that can't
/// run as they are, such as one whose module is turned off, are left out.
pub fn new_file_tasks(store: &Store, registry: &Registry) -> Result<Vec<NewFileTask>> {
    let on = modules_on(store, registry)?;
    Ok(store
        .tasks()?
        .into_iter()
        .filter(|task| task.enabled)
        .filter_map(|task| {
            let recipe = Recipe::from_json(&task.recipe).ok()?;
            registry.check_recipe(&recipe, |id| on.contains(&id)).ok()?;
            let folders = recipe.watched_folders();
            (!folders.is_empty()).then_some(NewFileTask {
                task_id: task.id,
                folders,
            })
        })
        .collect())
}

/// Turns a task on or off, keeping the recipe's own `enabled` in step.
/// The ready-made tasks already made, by id, so each is made only once.
const READY_MADE: &str = "tasks.readyMade";
/// Set once the first-run setup is done.
const SETUP_DONE: &str = "setup.done";

/// Makes every module's ready-made tasks that haven't been made before, switched off.
/// Each is made once: a ready-made task the user deleted doesn't come back. Returns the
/// tasks it made.
pub fn make_ready_made_tasks(store: &Store, registry: &Registry, now: Timestamp) -> Result<Vec<TaskRow>> {
    let mut made: Vec<String> = store
        .setting(READY_MADE)?
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    let mut new = Vec::new();
    for recipe in registry.ready_made() {
        let Some(id) = recipe.builtin.clone() else { continue };
        if made.contains(&id) {
            continue;
        }
        let task = match save_task(store, registry, None, &recipe, now) {
            Ok(task) => task,
            // One that needs something from the user first, such as a folder this PC
            // doesn't have, is still made. It starts off, and its line says what it needs.
            Err(EngineError::Step(_)) => {
                let task = store.add_task(recipe.name.trim(), false, &recipe.to_json()?, now)?;
                store.task(task)?.ok_or(EngineError::NoTask(task))?
            }
            Err(error) => return Err(error),
        };
        new.push(task);
        made.push(id);
    }
    if !new.is_empty() {
        let json = serde_json::to_string(&made).map_err(|error| EngineError::Plan(error.to_string()))?;
        store.set_setting(READY_MADE, &json)?;
    }
    Ok(new)
}

/// Whether the first-run setup is done.
pub fn setup_done(store: &Store) -> Result<bool> {
    Ok(store.setting(SETUP_DONE)?.is_some())
}

/// Marks the first-run setup as done.
pub fn finish_setup(store: &Store) -> Result<()> {
    Ok(store.set_setting(SETUP_DONE, "1")?)
}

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
    fn a_copy_starts_off_without_the_shortcut() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        let mut recipe = delete_files_recipe("C:\\a");
        recipe.when = vec![Trigger::Shortcut {
            keys: "Win+Ctrl+Alt+D".into(),
            dont_ask: false,
        }];
        recipe.builtin = Some("delete-files".into());
        let original = save_task(&store, &registry, None, &recipe, now()).unwrap();

        let copy = duplicate_task(&store, &registry, original.id, now()).unwrap();
        assert_eq!(copy.name, "Delete files (copy)");
        assert!(!copy.enabled);
        let copied = Recipe::from_json(&copy.recipe).unwrap();
        assert_eq!(copied.when, vec![Trigger::Button]);
        assert_eq!(copied.builtin, None);
        assert_eq!(copied.steps, recipe.steps);

        let again = duplicate_task(&store, &registry, original.id, now()).unwrap();
        assert_eq!(again.name, "Delete files (copy 2)");
        assert!(duplicate_task(&store, &registry, 999, now()).is_err());
    }

    #[test]
    fn ready_made_tasks_are_made_once_and_start_off() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        let made = make_ready_made_tasks(&store, &registry, now()).unwrap();
        assert_eq!(made.len(), 2);
        assert_eq!(made[0].name, "Clear junk");
        assert!(!made[0].enabled);
        let recipe = Recipe::from_json(&made[0].recipe).unwrap();
        assert_eq!(recipe.builtin.as_deref(), Some("clear-junk"));
        // Made even though it needs a folder first; the task list says so.
        assert_eq!(made[1].name, "Clear somewhere");
        assert!(!made[1].enabled);
        let recipe = Recipe::from_json(&made[1].recipe).unwrap();
        assert!(registry.check_recipe(&recipe, |_| true).is_err());

        assert!(make_ready_made_tasks(&store, &registry, now()).unwrap().is_empty());
        store.delete_task(made[0].id).unwrap();
        assert!(
            make_ready_made_tasks(&store, &registry, now()).unwrap().is_empty(),
            "a deleted ready-made task stays deleted"
        );
    }

    #[test]
    fn setup_is_done_once_finished() {
        let (store, _registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        assert!(!setup_done(&store).unwrap());
        finish_setup(&store).unwrap();
        assert!(setup_done(&store).unwrap());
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
    fn a_shortcut_is_saved_tidy_and_used_once() {
        let (store, registry, dir) = setup();
        let store = store.into_inner().unwrap();
        let with_keys = |name: &str, keys: &str| {
            let mut recipe = delete_files_recipe(&dir.path().display().to_string());
            recipe.name = name.into();
            recipe.when = vec![Trigger::Shortcut {
                keys: keys.into(),
                dont_ask: false,
            }];
            recipe
        };
        let first = save_task(&store, &registry, None, &with_keys("First", "alt+ctrl+k"), now()).unwrap();
        assert!(first.recipe.contains("\"Ctrl+Alt+K\""));

        let clash = save_task(&store, &registry, None, &with_keys("Second", "Ctrl+Alt+K"), now());
        assert_eq!(
            clash.unwrap_err().to_string(),
            "Ctrl+Alt+K already runs \"First\". Pick other keys."
        );
        // Saving the first task again with its own keys is fine.
        save_task(
            &store,
            &registry,
            Some(first.id),
            &with_keys("First", "Ctrl+Alt+K"),
            now(),
        )
        .unwrap();

        let bad = save_task(&store, &registry, None, &with_keys("Third", "K"), now());
        assert!(bad.unwrap_err().to_string().contains("in the way of typing"));

        let second = save_task(&store, &registry, None, &with_keys("Second", "Ctrl+Alt+L"), now()).unwrap();
        set_task_enabled(&store, second.id, false, now()).unwrap();
        let on: Vec<String> = shortcut_tasks(&store, true)
            .unwrap()
            .into_iter()
            .map(|task| task.keys.to_string())
            .collect();
        assert_eq!(on, ["Ctrl+Alt+K"]);
        assert_eq!(shortcut_tasks(&store, false).unwrap().len(), 2);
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

    #[test]
    fn only_a_task_that_asks_can_skip_asking() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        let mut off = delete_files_recipe("C:\\a");
        off.name = "Off".into();
        off.steps = vec![handyman_tasks::Step::new("fakeShutDown")];
        off.when = vec![Trigger::Shortcut {
            keys: "Ctrl+Alt+O".into(),
            dont_ask: false,
        }];
        assert!(needs_yes(&registry, &off));
        let task = save_task(&store, &registry, None, &off, now()).unwrap();

        let changed = set_shortcut_dont_ask(&store, &registry, task.id, true, now()).unwrap();
        assert!(Recipe::from_json(&changed.recipe).unwrap().shortcut_dont_ask());
        let listed = shortcut_tasks(&store, false).unwrap();
        assert!(listed[0].dont_ask);
        let back = set_shortcut_dont_ask(&store, &registry, task.id, false, now()).unwrap();
        assert!(!Recipe::from_json(&back.recipe).unwrap().shortcut_dont_ask());

        // Deleting files always keeps its checks, and a task needs keys to have this.
        let mut files = delete_files_recipe("C:\\b");
        files.when = off.when.clone();
        files.when[0] = Trigger::Shortcut {
            keys: "Ctrl+Alt+F".into(),
            dont_ask: false,
        };
        assert!(!needs_yes(&registry, &files));
        let files = save_task(&store, &registry, None, &files, now()).unwrap();
        let error = set_shortcut_dont_ask(&store, &registry, files.id, true, now()).unwrap_err();
        assert!(error.to_string().contains("doesn't ask"), "{error}");
        let mut keyless = off.clone();
        keyless.name = "Keyless".into();
        keyless.when = vec![Trigger::Button];
        let keyless = save_task(&store, &registry, None, &keyless, now()).unwrap();
        let error = set_shortcut_dont_ask(&store, &registry, keyless.id, true, now()).unwrap_err();
        assert!(error.to_string().contains("no keyboard shortcut"), "{error}");
    }

    #[test]
    fn a_shortcut_asks_again_when_its_keys_or_asking_steps_change() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        let mut recipe = delete_files_recipe("C:\\a");
        recipe.name = "Close Teams".into();
        recipe.steps = vec![handyman_tasks::Step::new("fakeShutDown")];
        recipe.when = vec![Trigger::Shortcut {
            keys: "Ctrl+Alt+T".into(),
            dont_ask: false,
        }];
        let task = save_task(&store, &registry, None, &recipe, now()).unwrap();
        let dont_ask = |row: &TaskRow| Recipe::from_json(&row.recipe).unwrap().shortcut_dont_ask();
        let saved = |row: &TaskRow| Recipe::from_json(&row.recipe).unwrap();
        let quiet = |store: &Store| set_shortcut_dont_ask(store, &registry, task.id, true, now()).unwrap();

        // A step's settings changing, or a step that doesn't ask, keeps it.
        let mut same = saved(&quiet(&store));
        same.steps[0].params.insert("closeEverythingFirst".into(), false.into());
        same.steps.push(handyman_tasks::Step::new("fakeRun"));
        same.when = vec![Trigger::Shortcut {
            keys: "Alt+Ctrl+T".into(),
            dont_ask: true,
        }];
        assert!(dont_ask(
            &save_task(&store, &registry, Some(task.id), &same, now()).unwrap()
        ));

        // Another step that asks, in place of the old one or beside it, asks again.
        let mut restart = saved(&quiet(&store));
        restart.steps = vec![handyman_tasks::Step::new("fakeRestart")];
        assert!(!dont_ask(
            &save_task(&store, &registry, Some(task.id), &restart, now()).unwrap()
        ));
        let mut both = saved(&quiet(&store));
        both.steps.push(handyman_tasks::Step::new("fakeShutDown"));
        assert!(!dont_ask(
            &save_task(&store, &registry, Some(task.id), &both, now()).unwrap()
        ));

        // So do other keys.
        let mut keys = saved(&quiet(&store));
        keys.when = vec![Trigger::Shortcut {
            keys: "Ctrl+Alt+Y".into(),
            dont_ask: true,
        }];
        assert!(!dont_ask(
            &save_task(&store, &registry, Some(task.id), &keys, now()).unwrap()
        ));

        // A task with no step that asks never keeps the flag, even a new one.
        let mut files = saved(&quiet(&store));
        files.steps = vec![handyman_tasks::Step::new("fakeRun")];
        let files = save_task(&store, &registry, Some(task.id), &files, now()).unwrap();
        assert!(!dont_ask(&files));
        let mut new = saved(&files);
        new.name = "New".into();
        new.when = vec![Trigger::Shortcut {
            keys: "Ctrl+Alt+N".into(),
            dont_ask: true,
        }];
        assert!(!dont_ask(&save_task(&store, &registry, None, &new, now()).unwrap()));

        // Keys given to a task that had none, as a restore does, keep it.
        let mut asking = saved(&files);
        asking.steps = vec![handyman_tasks::Step::new("fakeShutDown")];
        save_task(&store, &registry, Some(task.id), &asking, now()).unwrap();
        let with_keys = saved(&quiet(&store));
        let mut keyless = with_keys.clone();
        keyless.when = vec![Trigger::Button];
        save_task(&store, &registry, Some(task.id), &keyless, now()).unwrap();
        assert!(dont_ask(
            &save_task(&store, &registry, Some(task.id), &with_keys, now()).unwrap()
        ));

        // Keys saved before they were tidied are the same keys written another way.
        let mut untidy = saved(&quiet(&store));
        untidy.when = vec![Trigger::Shortcut {
            keys: "alt+ctrl+t".into(),
            dont_ask: true,
        }];
        store
            .update_task(task.id, &untidy.name, true, &untidy.to_json().unwrap(), now())
            .unwrap();
        untidy.when = vec![Trigger::Shortcut {
            keys: "Ctrl+Alt+T".into(),
            dont_ask: true,
        }];
        assert!(dont_ask(
            &save_task(&store, &registry, Some(task.id), &untidy, now()).unwrap()
        ));
    }
}
