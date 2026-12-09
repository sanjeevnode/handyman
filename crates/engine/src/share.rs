//! Tasks as files: one task as a recipe to share, and every task with the settings as one
//! backup.
//!
//! A file can come from anywhere, so what it brings is checked like a task typed in, and
//! shown to the user before anything is saved. An imported recipe always arrives off. A
//! restored task keeps its switch, except one that runs a command, which comes back off.

use std::collections::BTreeMap;

use handyman_module::Registry;
use handyman_store::{Store, TaskRow, Timestamp};
use handyman_tasks::{FORMAT, Recipe, Trigger};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{EngineError, Result, icons, never_touch_list, save_task, shortcut_tasks, updates};

/// The largest recipe or backup file Handyman reads. A backup of a few hundred tasks is
/// well under it.
pub const LARGEST_FILE: u64 = 4 * 1024 * 1024;

/// The newest backup format this build reads and writes.
pub const BACKUP_FORMAT: u32 = 1;

/// Settings that describe this moment rather than the user's choices. They stay out of
/// backups, and a restore keeps them as they are.
const NOT_BACKED_UP: &[&str] = &["tasks.paused", updates::CHECKED_AT, updates::TOLD, icons::ICONS];

/// Set once the first-run setup is done. A restore marks it done.
const SETUP_DONE: &str = "setup.done";

/// One task as a recipe file, ready to share. The ready-made mark is left out: it means
/// something only on the PC that made the task, so the copy is an ordinary task.
pub fn recipe_file(store: &Store, id: i64) -> Result<String> {
    let task = store.task(id)?.ok_or(EngineError::NoTask(id))?;
    let mut recipe = Recipe::from_json(&task.recipe)?;
    recipe.format = FORMAT;
    recipe.builtin = None;
    Ok(recipe.to_json()? + "\n")
}

/// Names Windows keeps for devices. A file named one of these, or one of these and then a
/// dot and anything ("NUL.old.lnk"), is the device and not a file.
const RESERVED_NAMES: [&str; 30] = [
    "CON", "PRN", "AUX", "NUL", "COM0", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "COM¹",
    "COM²", "COM³", "LPT0", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9", "LPT¹", "LPT²",
    "LPT³",
];

/// Whether Windows would take a file of this name for a device.
fn is_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    RESERVED_NAMES
        .iter()
        .any(|reserved| reserved.eq_ignore_ascii_case(stem))
}

/// A task's name made safe as a file name, without its ending: no characters Windows
/// refuses, no dots or spaces at the end, at most 80 characters.
pub fn safe_file_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let safe = safe.split_whitespace().collect::<Vec<_>>().join(" ");
    let safe: String = safe.chars().take(80).collect();
    let safe = safe.trim_end_matches(['.', ' ']);
    if safe.is_empty() {
        "Task".into()
    } else if is_device_name(safe) {
        format!("Task {safe}")
    } else {
        safe.into()
    }
}

/// An imported recipe as it would be saved, with what was changed on the way in.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Incoming {
    /// Off, as an ordinary task, with a name and keys of its own.
    pub recipe: Recipe,
    /// What changed and why, one sentence each.
    pub notes: Vec<String>,
}

/// Reads a recipe file for the user to look over. Nothing is saved.
pub fn read_recipe(store: &Store, registry: &Registry, text: &str) -> Result<Incoming> {
    if looks_like_backup(text) {
        return Err(EngineError::Plan(
            "This is a Handyman backup, not a task. Restore it from Settings, under Back up and restore.".into(),
        ));
    }
    let recipe = Recipe::from_json(text)?;
    registry.check_recipe(&recipe, |_| true)?;
    welcome(store, recipe)
}

/// Saves an imported recipe as a new task, off. The checks of [`read_recipe`] run again,
/// so a name or keys taken in the meantime are still dealt with.
pub fn import_recipe(store: &Store, registry: &Registry, recipe: &Recipe, now: Timestamp) -> Result<TaskRow> {
    let incoming = welcome(store, recipe.clone())?;
    save_task(store, registry, None, &incoming.recipe, now)
}

/// The recipe as it would arrive: off, ordinary, and with a name and keys no other task has.
fn welcome(store: &Store, mut recipe: Recipe) -> Result<Incoming> {
    let mut notes = Vec::new();
    recipe.enabled = false;
    recipe.builtin = None;
    recipe.name = recipe.name.trim().to_owned();

    let taken: Vec<String> = store
        .tasks()?
        .into_iter()
        .map(|task| task.name.to_lowercase())
        .collect();
    let name = free_name(&recipe.name, |name| !taken.contains(&name.to_lowercase()));
    if name != recipe.name {
        notes.push(format!(
            "A task called \"{}\" is already here, so this one is called \"{name}\".",
            recipe.name
        ));
        recipe.name = name;
    }

    if let Some(keys) = recipe.shortcut()
        && let Some(other) = shortcut_tasks(store, false)?
            .into_iter()
            .find(|other| other.keys == keys)
    {
        drop_shortcut(&mut recipe);
        notes.push(format!(
            "Its shortcut, {keys}, already runs \"{}\", so it comes without one.",
            other.name
        ));
    }
    if recipe.shortcut_dont_ask() {
        for trigger in &mut recipe.when {
            if let Trigger::Shortcut { dont_ask, .. } = trigger {
                *dont_ask = false;
            }
        }
        notes.push(
            "Its shortcut asks before it runs, as every new one does. You can change that in Settings, under Keyboard shortcuts."
                .into(),
        );
    }
    Ok(Incoming { recipe, notes })
}

/// "Name", or "Name (imported)", "Name (imported 2)" and on, whichever is free first.
/// A name that already ends in "(imported …)" counts from its start.
fn free_name(name: &str, free: impl Fn(&str) -> bool) -> String {
    if free(name) {
        return name.to_owned();
    }
    let name = name
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once(" (imported"))
        .filter(|(_, number)| number.is_empty() || number.trim_start().parse::<u32>().is_ok())
        .map_or(name, |(start, _)| start);
    std::iter::once(name.to_owned())
        .chain(std::iter::once(format!("{name} (imported)")))
        .chain((2..).map(|n| format!("{name} (imported {n})")))
        .find(|candidate| free(candidate))
        .expect("some number is free")
}

/// Takes the keyboard shortcut off a task. One with nothing else to start it gets a
/// button, so it can still be run.
fn drop_shortcut(recipe: &mut Recipe) {
    recipe
        .when
        .retain(|trigger| !matches!(trigger, Trigger::Shortcut { .. }));
    if recipe.when.is_empty() {
        recipe.when.push(Trigger::Button);
    }
}

/// Every task and setting, as one file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    /// Marks the file as a Handyman backup, and gives its format.
    pub handyman_backup: u32,
    /// The version of Handyman that made it, such as "0.2.6".
    pub made_with: String,
    pub made_at: Timestamp,
    pub tasks: Vec<Recipe>,
    /// The saved settings, by key, as the JSON each is kept as.
    pub settings: BTreeMap<String, Value>,
}

/// Makes a backup of every task and setting. Also returns how many tasks couldn't be
/// read, and so are not in it.
pub fn make_backup(store: &Store, made_with: &str, now: Timestamp) -> Result<(Backup, usize)> {
    let mut tasks = Vec::new();
    let mut unreadable = 0;
    for task in store.tasks()? {
        match Recipe::from_json(&task.recipe) {
            Ok(mut recipe) => {
                recipe.enabled = task.enabled;
                tasks.push(recipe);
            }
            Err(_) => unreadable += 1,
        }
    }
    let settings = store
        .settings()?
        .into_iter()
        .filter(|(key, _)| !NOT_BACKED_UP.contains(&key.as_str()))
        // Every setting is kept as JSON; anything else isn't one of Handyman's.
        .filter_map(|(key, value)| Some((key, serde_json::from_str(&value).ok()?)))
        .collect();
    let backup = Backup {
        handyman_backup: BACKUP_FORMAT,
        made_with: made_with.to_owned(),
        made_at: now,
        tasks,
        settings,
    };
    Ok((backup, unreadable))
}

/// The backup as the file is written.
pub fn backup_file(backup: &Backup) -> String {
    serde_json::to_string_pretty(backup).expect("a backup always serializes") + "\n"
}

fn looks_like_backup(text: &str) -> bool {
    serde_json::from_str::<Value>(text).is_ok_and(|value| value.get("handymanBackup").is_some())
}

/// Reads a backup file. Its tasks are checked one by one in [`plan_restore`].
pub fn read_backup(text: &str) -> Result<Backup> {
    let value: Value = serde_json::from_str(text)
        .map_err(|_| EngineError::Plan("This file isn't a Handyman backup: it can't be read.".into()))?;
    let Some(format) = value.get("handymanBackup") else {
        let why = if value.get("do").is_some() {
            "This is a task's recipe, not a backup. Import it from Tasks."
        } else {
            "This file isn't a Handyman backup."
        };
        return Err(EngineError::Plan(why.into()));
    };
    if format.as_u64().is_some_and(|format| format > u64::from(BACKUP_FORMAT)) {
        return Err(EngineError::Plan(
            "This backup was made by a newer version of Handyman. Update Handyman, then restore it.".into(),
        ));
    }
    serde_json::from_value(value).map_err(|error| EngineError::Plan(format!("This backup can't be read: {error}.")))
}

/// One task of a backup, as a restore would bring it back.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
    pub name: String,
    pub enabled: bool,
    /// Why it comes back changed, such as off or without its shortcut.
    pub note: Option<String>,
}

/// What a restore would do, for the user to look over first.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestorePlan {
    pub made_with: String,
    pub made_at: Timestamp,
    /// The tasks it brings back, in the backup's order.
    pub tasks: Vec<Restored>,
    /// Tasks in the backup that can't be used here, one sentence each.
    pub left_out: Vec<String>,
    /// How many settings it brings back.
    pub settings: usize,
    /// The tasks here now. A restore replaces them all.
    pub tasks_now: usize,
}

/// The backup's tasks as they would be saved, each with why it changed, and the ones left out.
fn incoming_tasks(registry: &Registry, backup: &Backup) -> (Vec<(Recipe, Option<String>)>, Vec<String>) {
    let mut tasks: Vec<(Recipe, Option<String>)> = Vec::new();
    let mut left_out = Vec::new();
    for recipe in &backup.tasks {
        let name = recipe.name.trim();
        if let Err(why) = recipe.check() {
            left_out.push(format!("\"{name}\" can't be used: {why}."));
            continue;
        }
        if let Some(step) = recipe.steps.iter().find(|step| registry.owner_of(&step.kind).is_none()) {
            left_out.push(format!(
                "\"{name}\" uses \"{}\", which this version of Handyman doesn't have.",
                step.kind
            ));
            continue;
        }
        let mut recipe = recipe.clone();
        let mut notes = Vec::new();
        let runs_code = recipe
            .steps
            .iter()
            .any(|step| registry.action(&step.kind).is_some_and(|action| action.runs_code));
        if runs_code && recipe.enabled {
            recipe.enabled = false;
            notes.push("It runs a command, so it comes back off. Turn it on after a look.".to_owned());
        }
        if let Some(keys) = recipe.shortcut()
            && let Some((other, _)) = tasks.iter().find(|(other, _)| other.shortcut().as_ref() == Some(&keys))
        {
            let other = other.name.clone();
            drop_shortcut(&mut recipe);
            notes.push(format!(
                "Its shortcut, {keys}, also runs \"{other}\", so it comes back without one."
            ));
        }
        tasks.push((recipe, (!notes.is_empty()).then(|| notes.join(" "))));
    }
    (tasks, left_out)
}

/// Works out what restoring `backup` would do. Nothing is changed.
pub fn plan_restore(store: &Store, registry: &Registry, backup: &Backup) -> Result<RestorePlan> {
    let (tasks, left_out) = incoming_tasks(registry, backup);
    Ok(RestorePlan {
        made_with: backup.made_with.clone(),
        made_at: backup.made_at,
        tasks: tasks
            .into_iter()
            .map(|(recipe, note)| Restored {
                name: recipe.name.trim().to_owned(),
                enabled: recipe.enabled,
                note,
            })
            .collect(),
        left_out,
        settings: backup
            .settings
            .keys()
            .filter(|key| !NOT_BACKED_UP.contains(&key.as_str()))
            .count(),
        tasks_now: store.task_count()? as usize,
    })
}

/// Replaces every task and setting with the backup's, as one change: if any part fails,
/// nothing changes.
///
/// A task here now with the same ready-made mark, or else the same name, is saved over,
/// so its runs stay with it in Activity. Tasks the backup doesn't have are deleted; their
/// runs stay in Activity under the names they had.
pub fn restore_backup(store: &Store, registry: &Registry, backup: &Backup, now: Timestamp) -> Result<RestorePlan> {
    let plan = plan_restore(store, registry, backup)?;
    let (tasks, _) = incoming_tasks(registry, backup);
    store.in_one_go(|| {
        for (key, _) in store.settings()? {
            if !NOT_BACKED_UP.contains(&key.as_str()) {
                store.remove_setting(&key)?;
            }
        }
        for (key, value) in &backup.settings {
            if !NOT_BACKED_UP.contains(&key.as_str()) {
                store.set_setting(key, &value.to_string())?;
            }
        }
        store.set_setting(SETUP_DONE, "1")?;
        // A list that can't be read would stop every task, so it isn't restored at all.
        never_touch_list(store).map_err(|_| {
            EngineError::Plan("The backup's Never touch list can't be read, so nothing was restored.".into())
        })?;

        let mut here = store.tasks()?;
        let mut over = Vec::new();
        for (recipe, _) in &tasks {
            let same = |task: &TaskRow| {
                let builtin = Recipe::from_json(&task.recipe).ok().and_then(|saved| saved.builtin);
                match (&recipe.builtin, builtin) {
                    (Some(wanted), Some(saved)) => *wanted == saved,
                    _ => task.name.eq_ignore_ascii_case(recipe.name.trim()),
                }
            };
            over.push(here.iter().position(same).map(|at| here.remove(at).id));
        }
        // Tasks the backup doesn't have go first, then every task is written without its
        // keys, so keys a task here still holds can't stand in the way of another's.
        for task in here {
            store.delete_task(task.id)?;
        }
        let mut ids = Vec::new();
        for ((recipe, _), id) in tasks.iter().zip(over) {
            let mut keyless = recipe.clone();
            drop_shortcut(&mut keyless);
            let (name, json) = (recipe.name.trim(), keyless.to_json()?);
            ids.push(match id {
                Some(id) => {
                    store.update_task(id, name, false, &json, now)?;
                    id
                }
                None => store.add_task(name, false, &json, now)?,
            });
        }
        for ((recipe, _), id) in tasks.iter().zip(ids) {
            store.clear_preview_approval(id)?;
            match save_task(store, registry, Some(id), recipe, now) {
                Ok(_) => {}
                // Settings that need something from the user first, such as a folder, are
                // kept as they are, off, and the task's line says what it needs.
                Err(EngineError::Step(_)) => {
                    let json = Recipe {
                        enabled: false,
                        ..recipe.clone()
                    }
                    .to_json()?;
                    store.update_task(id, recipe.name.trim(), false, &json, now)?;
                }
                Err(error) => return Err(error),
            }
        }
        Ok(())
    })?;
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

    fn saved(store: &Store, recipe: &Recipe) -> TaskRow {
        save_task(store, &setup().1, None, recipe, now()).unwrap()
    }

    fn with_shortcut(mut recipe: Recipe, name: &str, keys: &str) -> Recipe {
        recipe.name = name.into();
        recipe.when = vec![Trigger::Shortcut {
            keys: keys.into(),
            dont_ask: false,
        }];
        recipe
    }

    fn run_command(name: &str) -> Recipe {
        Recipe {
            name: name.into(),
            steps: vec![handyman_tasks::Step::new("fakeRun")],
            ..delete_files_recipe("C:\\a")
        }
    }

    #[test]
    fn a_recipe_file_leaves_out_the_ready_made_mark() {
        let (store, _registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        let mut recipe = delete_files_recipe("C:\\Junk");
        recipe.builtin = Some("clear-junk".into());
        let task = saved(&store, &recipe);

        let file = recipe_file(&store, task.id).unwrap();
        let back = Recipe::from_json(&file).unwrap();
        assert_eq!(back.builtin, None);
        assert_eq!(back.steps, recipe.steps);
        assert!(file.ends_with("}\n"));
        assert!(matches!(recipe_file(&store, 99), Err(EngineError::NoTask(99))));
    }

    #[test]
    fn an_imported_recipe_arrives_off_with_a_name_and_keys_of_its_own() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        saved(
            &store,
            &with_shortcut(delete_files_recipe("C:\\a"), "Tidy", "Ctrl+Alt+T"),
        );

        let mut file = with_shortcut(delete_files_recipe("C:\\b"), "Tidy", "ctrl+alt+t");
        file.builtin = Some("clear-junk".into());
        let incoming = read_recipe(&store, &registry, &file.to_json().unwrap()).unwrap();
        assert!(!incoming.recipe.enabled);
        assert_eq!(incoming.recipe.builtin, None);
        assert_eq!(incoming.recipe.name, "Tidy (imported)");
        assert_eq!(incoming.recipe.when, [Trigger::Button]);
        assert_eq!(
            incoming.notes,
            [
                "A task called \"Tidy\" is already here, so this one is called \"Tidy (imported)\".",
                "Its shortcut, Ctrl+Alt+T, already runs \"Tidy\", so it comes without one.",
            ]
        );

        // Turned back on in the window, it's still saved off.
        let mut sent = incoming.recipe.clone();
        sent.enabled = true;
        let task = import_recipe(&store, &registry, &sent, now()).unwrap();
        assert!(!task.enabled);
        assert_eq!(task.name, "Tidy (imported)");
        let again = import_recipe(&store, &registry, &incoming.recipe, now()).unwrap();
        assert_eq!(again.name, "Tidy (imported 2)");
    }

    #[test]
    fn an_imported_shortcut_asks_first() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        let mut file = with_shortcut(delete_files_recipe("C:\\a"), "Off", "Ctrl+Alt+O");
        file.steps = vec![handyman_tasks::Step::new("fakeShutDown")];
        file.when = vec![Trigger::Shortcut {
            keys: "Ctrl+Alt+O".into(),
            dont_ask: true,
        }];
        let incoming = read_recipe(&store, &registry, &file.to_json().unwrap()).unwrap();
        assert!(!incoming.recipe.shortcut_dont_ask());
        assert_eq!(incoming.recipe.shortcut().unwrap().to_string(), "Ctrl+Alt+O");
        assert_eq!(incoming.notes.len(), 1);
        assert!(incoming.notes[0].contains("asks before it runs"));
        let task = import_recipe(&store, &registry, &file, now()).unwrap();
        assert!(!Recipe::from_json(&task.recipe).unwrap().shortcut_dont_ask());
    }

    #[test]
    fn task_names_become_safe_file_names() {
        assert_eq!(safe_file_name("Clear Temp folder"), "Clear Temp folder");
        assert_eq!(safe_file_name("Back up: D:\\code / *.rs?"), "Back up D code .rs");
        assert_eq!(safe_file_name("Tidy..."), "Tidy");
        assert_eq!(safe_file_name("   "), "Task");
        assert_eq!(safe_file_name(&"a".repeat(200)).len(), 80);
        assert_eq!(safe_file_name(&format!("{}.  x", "a".repeat(79))), "a".repeat(79));
        assert_eq!(safe_file_name("NUL"), "Task NUL");
        assert_eq!(safe_file_name("com1"), "Task com1");
        assert_eq!(safe_file_name("NUL.old"), "Task NUL.old");
        assert_eq!(safe_file_name("Aux. cleanup"), "Task Aux. cleanup");
        assert_eq!(safe_file_name("lpt¹"), "Task lpt¹");
        assert_eq!(safe_file_name("Console"), "Console");
        assert_eq!(safe_file_name("Nullify temp"), "Nullify temp");
        assert_eq!(safe_file_name("COM10"), "COM10");
    }

    #[test]
    fn a_recipe_that_cant_be_used_says_why() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        let unknown = Recipe {
            steps: vec![handyman_tasks::Step::new("makeCoffee")],
            ..delete_files_recipe("C:\\a")
        };
        let error = read_recipe(&store, &registry, &unknown.to_json().unwrap()).unwrap_err();
        assert!(error.to_string().contains("makeCoffee"), "{error}");

        let newer = delete_files_recipe("C:\\a")
            .to_json()
            .unwrap()
            .replace("\"format\": 1", "\"format\": 9");
        assert!(matches!(
            read_recipe(&store, &registry, &newer),
            Err(EngineError::Recipe(_))
        ));
        assert!(read_recipe(&store, &registry, "not json").is_err());

        let (backup, _) = make_backup(&store, "0.2.6", now()).unwrap();
        let error = read_recipe(&store, &registry, &backup_file(&backup)).unwrap_err();
        assert!(error.to_string().contains("Restore it from Settings"), "{error}");
    }

    #[test]
    fn a_backup_holds_tasks_and_choices_but_not_the_moment() {
        let (store, _registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        let task = saved(&store, &delete_files_recipe("C:\\a"));
        crate::set_task_enabled(&store, task.id, false, now()).unwrap();
        store.set_setting("safety.neverTouch", r#"["C:\\Photos"]"#).unwrap();
        store.set_setting("tasks.paused", r#"{"until":null}"#).unwrap();
        store.set_setting(icons::ICONS, "[]").unwrap();
        store.set_setting("broken", "not json").unwrap();
        store.add_task("Unreadable", true, "{", now()).unwrap();

        let (backup, unreadable) = make_backup(&store, "0.2.6", now()).unwrap();
        assert_eq!(unreadable, 1);
        assert_eq!(backup.tasks.len(), 1);
        assert!(!backup.tasks[0].enabled, "the switch comes from the task");
        assert_eq!(backup.settings.keys().collect::<Vec<_>>(), ["safety.neverTouch"]);
        assert_eq!(backup.settings["safety.neverTouch"], serde_json::json!(["C:\\Photos"]));

        let read = read_backup(&backup_file(&backup)).unwrap();
        assert_eq!(read, backup);
    }

    #[test]
    fn files_that_arent_backups_say_what_they_are() {
        let recipe = delete_files_recipe("C:\\a").to_json().unwrap();
        let why = |text: &str| read_backup(text).unwrap_err().to_string();
        assert!(why(&recipe).contains("Import it from Tasks"));
        assert!(why("{}").contains("isn't a Handyman backup"));
        assert!(why("[").contains("can't be read"));
        let newer = r#"{"handymanBackup": 2, "madeWith": "9.0.0", "madeAt": "2027-01-01T00:00:00Z", "tasks": [], "settings": {}}"#;
        assert!(why(newer).contains("newer version"));
    }

    #[test]
    fn a_restore_replaces_everything_and_keeps_history_with_matching_tasks() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        // What the backup was made from.
        let mut junk = delete_files_recipe("C:\\Junk");
        junk.name = "Clear junk".into();
        junk.builtin = Some("clear-junk".into());
        let kept = with_shortcut(delete_files_recipe("C:\\Kept"), "Kept", "Ctrl+Alt+K");
        let made_from = Store::open_in_memory().unwrap();
        save_task(&made_from, &registry, None, &junk, now()).unwrap();
        save_task(&made_from, &registry, None, &kept, now()).unwrap();
        save_task(&made_from, &registry, None, &run_command("Build"), now()).unwrap();
        made_from.set_setting("files.own", "\"deleteForGood\"").unwrap();
        let (backup, _) = make_backup(&made_from, "0.2.6", now()).unwrap();

        // This PC: the same ready-made task under a new name, one the backup doesn't
        // have, and settings of its own.
        let mut renamed = junk.clone();
        renamed.name = "My junk".into();
        let here = saved(&store, &renamed);
        let run = store.start_run(Some(here.id), "My junk", "button", now()).unwrap();
        saved(
            &store,
            &with_shortcut(delete_files_recipe("C:\\Gone"), "Gone", "Ctrl+Alt+K"),
        );
        store
            .set_setting("apps.lists", r#"{"neverClose":["code.exe"]}"#)
            .unwrap();
        store.set_setting("tasks.paused", "{}").unwrap();

        let plan = restore_backup(&store, &registry, &backup, now()).unwrap();
        assert_eq!(plan.tasks_now, 2);
        assert_eq!(plan.tasks.len(), 3);
        let build = plan.tasks.iter().find(|task| task.name == "Build").unwrap();
        assert!(!build.enabled);
        assert!(build.note.as_deref().unwrap().contains("runs a command"));

        let names: Vec<_> = store.tasks().unwrap().into_iter().map(|task| task.name).collect();
        assert_eq!(names, ["Build", "Clear junk", "Kept"]);
        let junk_now = store
            .tasks()
            .unwrap()
            .into_iter()
            .find(|t| t.name == "Clear junk")
            .unwrap();
        assert_eq!(junk_now.id, here.id, "saved over, so its runs stay with it");
        assert_eq!(store.run(run).unwrap().unwrap().task_id, Some(here.id));

        assert_eq!(
            store.setting("files.own").unwrap().as_deref(),
            Some("\"deleteForGood\"")
        );
        assert_eq!(
            store.setting("apps.lists").unwrap(),
            None,
            "settings the backup lacks go back to usual"
        );
        assert_eq!(store.setting("tasks.paused").unwrap().as_deref(), Some("{}"));
        assert_eq!(store.setting("setup.done").unwrap().as_deref(), Some("1"));
    }

    #[test]
    fn a_restore_that_cant_finish_changes_nothing() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        saved(&store, &delete_files_recipe("C:\\a"));
        store.set_setting("files.own", "\"recycleBin\"").unwrap();
        let backup = Backup {
            handyman_backup: BACKUP_FORMAT,
            made_with: "0.2.6".into(),
            made_at: now(),
            tasks: vec![],
            settings: [("safety.neverTouch".to_string(), serde_json::json!("not a list"))].into(),
        };
        let error = restore_backup(&store, &registry, &backup, now()).unwrap_err();
        assert!(error.to_string().contains("nothing was restored"), "{error}");
        assert_eq!(store.task_count().unwrap(), 1);
        assert_eq!(store.setting("files.own").unwrap().as_deref(), Some("\"recycleBin\""));
        assert_eq!(store.setting("safety.neverTouch").unwrap(), None);
    }

    #[test]
    fn a_restore_leaves_out_what_cant_be_used_and_shares_no_keys() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        let mut no_name = delete_files_recipe("C:\\a");
        no_name.name = " ".into();
        let unknown = Recipe {
            name: "Coffee".into(),
            steps: vec![handyman_tasks::Step::new("makeCoffee")],
            ..delete_files_recipe("C:\\a")
        };
        // Needs a folder before it can run: kept, off.
        let needs_folder = Recipe {
            name: "Somewhere".into(),
            steps: vec![handyman_tasks::Step::new("deleteFiles")],
            ..delete_files_recipe("C:\\a")
        };
        let backup = Backup {
            handyman_backup: BACKUP_FORMAT,
            made_with: "0.2.6".into(),
            made_at: now(),
            tasks: vec![
                with_shortcut(delete_files_recipe("C:\\a"), "First", "Ctrl+Alt+K"),
                with_shortcut(delete_files_recipe("C:\\b"), "Second", "Ctrl+Alt+K"),
                no_name,
                unknown,
                needs_folder,
            ],
            settings: BTreeMap::new(),
        };
        let plan = restore_backup(&store, &registry, &backup, now()).unwrap();
        assert_eq!(plan.left_out.len(), 2);
        assert!(plan.left_out[1].contains("makeCoffee"));
        let second = &plan.tasks[1];
        assert_eq!(
            second.note.as_deref(),
            Some("Its shortcut, Ctrl+Alt+K, also runs \"First\", so it comes back without one.")
        );
        let tasks = store.tasks().unwrap();
        assert_eq!(tasks.len(), 3);
        let somewhere = tasks.iter().find(|task| task.name == "Somewhere").unwrap();
        assert!(!somewhere.enabled);
    }
}
