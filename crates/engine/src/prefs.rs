//! Small things the app remembers: whether tasks are paused, the ticks last used in the
//! confirmation box, the keys of the app's own shortcuts, and the general settings
//! (how long Activity keeps runs, and quiet notifications).

use std::collections::BTreeMap;

use handyman_module::Registry;
use handyman_store::{Store, Timestamp};
use handyman_tasks::{Keys, Recipe};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::Result;

const PAUSED: &str = "tasks.paused";
const APP_SHORTCUTS: &str = "shortcuts.app";
const GENERAL: &str = "app.general";

/// The shortest time Activity can keep runs: as long as Undo works, and then some.
pub const FEWEST_ACTIVITY_DAYS: u32 = 30;

/// Settings for the app as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct General {
    /// How many days Activity keeps a run. `None` keeps every run.
    pub activity_days: Option<u32>,
    /// Notifications only when something needs the user: a run that failed, or one
    /// waiting for an answer. Windows' Do not disturb holds them back either way.
    pub quiet: bool,
    /// Ask GitHub once a day whether a newer Handyman is out. Off unless turned on.
    pub check_for_updates: bool,
}

impl Default for General {
    fn default() -> Self {
        General {
            activity_days: Some(90),
            quiet: false,
            check_for_updates: false,
        }
    }
}

/// The general settings, as saved.
pub fn general(store: &Store) -> Result<General> {
    Ok(store
        .setting(GENERAL)?
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default())
}

/// Saves the general settings. Activity keeps runs for at least 30 days, so Undo still
/// has its lines.
pub fn set_general(store: &Store, general: General) -> Result<General> {
    let general = General {
        activity_days: general.activity_days.map(|days| days.max(FEWEST_ACTIVITY_DAYS)),
        ..general
    };
    let json = serde_json::to_string(&general).expect("settings always serialize");
    store.set_setting(GENERAL, &json)?;
    Ok(general)
}

/// Forgets the runs Activity no longer keeps. Returns how many went.
pub fn forget_old_runs(store: &Store, now: Timestamp) -> Result<usize> {
    let Some(days) = general(store)?.activity_days else {
        return Ok(0);
    };
    let before = now
        .checked_sub(jiff::SignedDuration::from_hours(i64::from(days) * 24))
        .unwrap_or(Timestamp::MIN);
    Ok(store.forget_runs_before(before)?)
}

fn last_settings_key(kind: &str) -> String {
    format!("steps.{kind}.last")
}

/// Pause all tasks: scheduled, startup and new-file runs wait. A task started by the
/// user (Run now, its shortcut) still runs. "Until restart" is the app's own, as it ends
/// when Handyman does, so it isn't saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "until", content = "at")]
pub enum Paused {
    /// Until this time, such as an hour from when it was paused.
    Time(Timestamp),
    /// Until the user turns tasks back on.
    TurnedOn,
}

impl Paused {
    /// Whether tasks are still paused at `now`.
    pub fn holds(self, now: Timestamp) -> bool {
        match self {
            Paused::Time(until) => now < until,
            Paused::TurnedOn => true,
        }
    }
}

/// Whether tasks are paused, and until when. A pause that ran out reads as none.
pub fn paused(store: &Store, now: Timestamp) -> Result<Option<Paused>> {
    Ok(store
        .setting(PAUSED)?
        .and_then(|json| serde_json::from_str::<Option<Paused>>(&json).ok())
        .flatten()
        .filter(|paused| paused.holds(now)))
}

/// Pauses all tasks, or with `None` turns them back on.
pub fn set_paused(store: &Store, paused: Option<Paused>) -> Result<()> {
    let json = serde_json::to_string(&paused).expect("a pause always serializes");
    Ok(store.set_setting(PAUSED, &json)?)
}

/// The settings last used for an action run on its own, such as the two ticks for
/// "Shut down" in the confirmation box. Empty if it hasn't run yet.
pub fn last_settings(store: &Store, kind: &str) -> Result<Map<String, Value>> {
    Ok(store
        .setting(&last_settings_key(kind))?
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default())
}

/// Remembers the settings an action ran with, for next time.
pub fn set_last_settings(store: &Store, kind: &str, settings: &Map<String, Value>) -> Result<()> {
    let json = serde_json::to_string(settings).expect("settings always serialize");
    Ok(store.set_setting(&last_settings_key(kind), &json)?)
}

/// The keys of the app's own shortcuts (the quick menu, the timer, Clean up now), by
/// name, where the user changed them. `None` means turned off; missing means the usual keys.
pub fn app_shortcuts(store: &Store) -> Result<BTreeMap<String, Option<String>>> {
    Ok(store
        .setting(APP_SHORTCUTS)?
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default())
}

/// Changes one of the app's own shortcuts. `None` turns it off.
pub fn set_app_shortcut(store: &Store, name: &str, keys: Option<&str>) -> Result<()> {
    let keys = match keys {
        Some(keys) => Some(Keys::parse(keys).map_err(crate::EngineError::Keys)?.to_string()),
        None => None,
    };
    let mut all = app_shortcuts(store)?;
    all.insert(name.to_string(), keys);
    let json = serde_json::to_string(&all).expect("shortcuts always serialize");
    Ok(store.set_setting(APP_SHORTCUTS, &json)?)
}

/// The tasks that are on and use only these modules' actions, such as every task that only
/// cleans, for Clean up now.
pub fn tasks_only_using(store: &Store, registry: &Registry, modules: &[&str]) -> Result<Vec<i64>> {
    let mut ids = Vec::new();
    for task in store.tasks()? {
        let Ok(recipe) = Recipe::from_json(&task.recipe) else {
            continue;
        };
        let only_cleans = !recipe.steps.is_empty()
            && recipe.steps.iter().all(|step| {
                registry
                    .owner_of(&step.kind)
                    .is_some_and(|module| modules.contains(&module.info().id))
            });
        if task.enabled && only_cleans {
            ids.push(task.id);
        }
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save_task;
    use crate::testing::*;

    #[test]
    fn a_pause_runs_out() {
        let (store, _registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        assert_eq!(paused(&store, now()).unwrap(), None);
        let hour_later = now() + jiff::SignedDuration::from_hours(1);
        set_paused(&store, Some(Paused::Time(hour_later))).unwrap();
        assert_eq!(paused(&store, now()).unwrap(), Some(Paused::Time(hour_later)));
        assert_eq!(paused(&store, hour_later).unwrap(), None);
        set_paused(&store, Some(Paused::TurnedOn)).unwrap();
        assert_eq!(paused(&store, hour_later).unwrap(), Some(Paused::TurnedOn));
        set_paused(&store, None).unwrap();
        assert_eq!(paused(&store, now()).unwrap(), None);
    }

    #[test]
    fn activity_keeps_90_days_unless_changed() {
        let (store, _registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        let days_ago = |days: i64| now() - jiff::SignedDuration::from_hours(days * 24);
        for days in [200, 100, 60, 10] {
            let run = store
                .start_run(None, "Clear Temp folder", "schedule", days_ago(days))
                .unwrap();
            store
                .add_activity(
                    run,
                    days_ago(days),
                    &[handyman_store::ActivityEntry {
                        kind: "deleted".into(),
                        path: Some("C:\\Temp\\a.log".into()),
                        detail: None,
                        bytes: Some(1),
                    }],
                )
                .unwrap();
            store
                .finish_run(
                    run,
                    handyman_store::Outcome::Done,
                    days_ago(days),
                    Default::default(),
                    "Deleted 1 item",
                )
                .unwrap();
        }
        // A run still going is never forgotten.
        store.start_run(None, "Long", "schedule", days_ago(300)).unwrap();

        assert_eq!(general(&store).unwrap(), General::default());
        assert_eq!(forget_old_runs(&store, now()).unwrap(), 2);
        assert_eq!(store.runs(10, None).unwrap().len(), 3);

        // At least 30 days, so Undo keeps its lines.
        let saved = set_general(
            &store,
            General {
                activity_days: Some(7),
                quiet: true,
                check_for_updates: false,
            },
        )
        .unwrap();
        assert_eq!(
            saved,
            General {
                activity_days: Some(30),
                quiet: true,
                check_for_updates: false,
            }
        );
        assert_eq!(forget_old_runs(&store, now()).unwrap(), 1);

        set_general(
            &store,
            General {
                activity_days: None,
                quiet: false,
                check_for_updates: false,
            },
        )
        .unwrap();
        assert_eq!(forget_old_runs(&store, now()).unwrap(), 0);
    }

    #[test]
    fn last_settings_are_remembered_by_action() {
        let (store, _registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        assert!(last_settings(&store, "shutDown").unwrap().is_empty());
        let ticks = serde_json::json!({ "cleanUpFirst": false });
        set_last_settings(&store, "shutDown", ticks.as_object().unwrap()).unwrap();
        assert_eq!(Value::Object(last_settings(&store, "shutDown").unwrap()), ticks);
        assert!(last_settings(&store, "restart").unwrap().is_empty());
    }

    #[test]
    fn app_shortcuts_can_change_or_turn_off() {
        let (store, _registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        set_app_shortcut(&store, "quickMenu", Some("ctrl+alt+space")).unwrap();
        set_app_shortcut(&store, "timer", None).unwrap();
        let saved = app_shortcuts(&store).unwrap();
        assert_eq!(saved["quickMenu"].as_deref(), Some("Ctrl+Alt+Space"));
        assert_eq!(saved["timer"], None);
        assert!(set_app_shortcut(&store, "timer", Some("Ctrl+Nonsense")).is_err());
    }

    #[test]
    fn finds_tasks_that_use_only_some_modules() {
        let (store, registry, dir) = setup();
        let store = store.into_inner().unwrap();
        let folder = dir.path().display().to_string();
        let cleans = save_task(&store, &registry, None, &delete_files_recipe(&folder), now()).unwrap();
        let mut mixed = delete_files_recipe(&folder);
        mixed.steps.extend(shut_down_recipe(&folder).steps);
        save_task(&store, &registry, None, &mixed, now()).unwrap();
        let mut off = delete_files_recipe(&folder);
        off.enabled = false;
        save_task(&store, &registry, None, &off, now()).unwrap();
        assert_eq!(tasks_only_using(&store, &registry, &["files"]).unwrap(), [cleans.id]);
        assert!(tasks_only_using(&store, &registry, &["cleaning"]).unwrap().is_empty());
    }
}
