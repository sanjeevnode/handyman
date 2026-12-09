//! The When, If, Do task model and the recipe file format.
//!
//! A task is stored in SQLite and can be exported as a JSON recipe. Each recipe carries a
//! format number, so older recipes keep working when the model grows.
//!
//! Triggers and conditions belong to the core. Actions belong to modules: a [`Step`] only
//! names its action type and carries its settings, and the module that owns that type
//! checks them (see the `handyman-module` crate). So adding a module never changes this
//! crate.

use serde::{Deserialize, Serialize};

mod keys;

pub use keys::Keys;

/// The newest recipe format this build understands.
pub const FORMAT: u32 = 1;

/// One task: what starts it, what must be true, and what it does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipe {
    pub format: u32,
    pub name: String,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    pub when: Vec<Trigger>,
    #[serde(rename = "if", default)]
    pub conditions: Vec<Condition>,
    #[serde(rename = "do")]
    pub steps: Vec<Step>,
    /// Set on the ready-made tasks Handyman makes itself, such as "clear-temp". Their steps
    /// are fixed: only their settings, schedule, shortcut and conditions change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin: Option<String>,
}

fn enabled_by_default() -> bool {
    true
}

/// What starts a task.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Trigger {
    /// The user clicks it, or picks it in the quick menu.
    Button,
    /// The PC starts and the user signs in.
    Startup,
    /// A repeating time.
    Schedule(Schedule),
    /// A new file arrives in a folder.
    NewFile { folder: String },
    /// A global keyboard shortcut, such as "Win+Ctrl+Alt+1". With `dont_ask`, a task
    /// that shuts down, restarts, signs out or closes apps runs at once from these keys,
    /// without the confirmation box. Written only when set.
    Shortcut {
        keys: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        dont_ask: bool,
    },
}

/// When a scheduled task runs.
///
/// - `daily`: every day at `time`.
/// - `weekly`: on each of `days` at `time`.
/// - `monthly`: on the first of `days` in the month (the first Monday, say), or on the
///   1st when `days` is empty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub repeat: Repeat,
    #[serde(default)]
    pub days: Vec<Weekday>,
    /// 24-hour local time, such as "21:00".
    pub time: String,
    /// If the PC was off at that time, run when it next starts.
    #[serde(default = "enabled_by_default")]
    pub catch_up: bool,
}

impl Schedule {
    /// The hour and minute of `time`, if it is a valid clock time like "21:00".
    pub fn clock(&self) -> Option<(i8, i8)> {
        clock_time(&self.time)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Repeat {
    Daily,
    Weekly,
    Monthly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

/// Something that must be true for the task to go ahead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Condition {
    PluggedIn,
    IdleFor { minutes: u32 },
    FreeSpaceBelow { drive: String, gb: u32 },
    ProjectNotChangedFor { days: u32 },
}

/// One thing the task does, such as `{ "type": "clearTemp", "olderThanDays": 2 }`.
///
/// `kind` names an action that a module owns ("clearTemp" belongs to Cleaning,
/// "cleanProjectFolders" to Developer cleaning). The other fields are that action's
/// settings, kept as they are so this crate never needs to know them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(flatten)]
    pub params: serde_json::Map<String, serde_json::Value>,
}

impl Step {
    pub fn new(kind: impl Into<String>) -> Self {
        Step {
            kind: kind.into(),
            params: serde_json::Map::new(),
        }
    }

    /// A step with settings, given as a JSON object such as `{"olderThanDays": 30}`.
    /// Anything but an object gives a step with no settings.
    pub fn with_settings(kind: impl Into<String>, settings: serde_json::Value) -> Self {
        Step {
            kind: kind.into(),
            params: match settings {
                serde_json::Value::Object(map) => map,
                _ => serde_json::Map::new(),
            },
        }
    }
}

impl Schedule {
    /// Once a week, on `day` at `time` ("20:00"), catching up if the PC was off.
    pub fn weekly(day: Weekday, time: &str) -> Self {
        Schedule {
            repeat: Repeat::Weekly,
            days: vec![day],
            time: time.into(),
            catch_up: true,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RecipeError {
    #[error("this recipe could not be read: {0}")]
    Json(#[from] serde_json::Error),
    #[error("this recipe is format {found}, but this version of Handyman only reads up to format {FORMAT}")]
    TooNew { found: u32 },
    #[error("the task needs a name")]
    NoName,
    #[error("the task needs at least one thing that starts it")]
    NoTrigger,
    #[error("the task needs at least one thing to do")]
    NoAction,
    #[error("one of the task's steps has no type")]
    StepWithoutType,
    #[error("\"{0}\" is not a time like 21:00")]
    BadTime(String),
    #[error("a weekly task needs at least one day")]
    NoDays,
    #[error("pick the folder to watch for new files")]
    NoWatchFolder,
    /// A keyboard shortcut that can't be used. The text is a whole sentence.
    #[error("{0}")]
    BadShortcut(String),
}

impl Recipe {
    /// A ready-made task that a module offers, with one step. It starts off: the first-run
    /// setup or the Tasks screen turns it on. `id` is unique across all modules.
    pub fn ready_made(id: &str, name: &str, when: Trigger, step: Step) -> Self {
        Recipe {
            format: FORMAT,
            name: name.into(),
            enabled: false,
            when: vec![when],
            conditions: Vec::new(),
            steps: vec![step],
            builtin: Some(id.into()),
        }
    }

    /// The task's keyboard shortcut, if it has one that can be used.
    pub fn shortcut(&self) -> Option<Keys> {
        self.when.iter().find_map(|trigger| match trigger {
            Trigger::Shortcut { keys, .. } => Keys::parse(keys).ok(),
            _ => None,
        })
    }

    /// Whether the task's keyboard shortcut runs it without the confirmation box.
    pub fn shortcut_dont_ask(&self) -> bool {
        self.when
            .iter()
            .any(|trigger| matches!(trigger, Trigger::Shortcut { dont_ask: true, .. }))
    }

    /// The folders the task watches for new files, as written (they can hold %VARS%).
    pub fn watched_folders(&self) -> Vec<String> {
        self.when
            .iter()
            .filter_map(|trigger| match trigger {
                Trigger::NewFile { folder } if !folder.trim().is_empty() => Some(folder.trim().to_owned()),
                _ => None,
            })
            .collect()
    }

    /// Reads and checks a recipe from JSON.
    pub fn from_json(text: &str) -> Result<Self, RecipeError> {
        let recipe: Recipe = serde_json::from_str(text)?;
        recipe.check()?;
        Ok(recipe)
    }

    /// Writes the recipe as pretty JSON, ready to save or share.
    pub fn to_json(&self) -> Result<String, RecipeError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Checks the things serde cannot: names, empty lists and times.
    pub fn check(&self) -> Result<(), RecipeError> {
        if self.format > FORMAT {
            return Err(RecipeError::TooNew { found: self.format });
        }
        if self.name.trim().is_empty() {
            return Err(RecipeError::NoName);
        }
        if self.when.is_empty() {
            return Err(RecipeError::NoTrigger);
        }
        if self.steps.is_empty() {
            return Err(RecipeError::NoAction);
        }
        if self.steps.iter().any(|step| step.kind.trim().is_empty()) {
            return Err(RecipeError::StepWithoutType);
        }
        for trigger in &self.when {
            match trigger {
                Trigger::Schedule(schedule) => {
                    if schedule.clock().is_none() {
                        return Err(RecipeError::BadTime(schedule.time.clone()));
                    }
                    if schedule.repeat == Repeat::Weekly && schedule.days.is_empty() {
                        return Err(RecipeError::NoDays);
                    }
                }
                Trigger::Shortcut { keys, .. } => {
                    Keys::parse(keys).map_err(RecipeError::BadShortcut)?;
                }
                Trigger::NewFile { folder } if folder.trim().is_empty() => {
                    return Err(RecipeError::NoWatchFolder);
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn clock_time(text: &str) -> Option<(i8, i8)> {
    let (hours, minutes) = text.split_once(':')?;
    let two_digits = |part: &str| part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit());
    if !two_digits(hours) || !two_digits(minutes) {
        return None;
    }
    let (hours, minutes) = (hours.parse::<i8>().ok()?, minutes.parse::<i8>().ok()?);
    (hours < 24 && minutes < 60).then_some((hours, minutes))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example from the architecture doc must keep working.
    const DOC_EXAMPLE: &str = r#"{
      "format": 1,
      "name": "Clean old node_modules",
      "enabled": true,
      "when": [{ "type": "schedule", "repeat": "weekly", "days": ["sun"], "time": "21:00" }],
      "if":   [{ "type": "projectNotChangedFor", "days": 14 }],
      "do":   [{ "type": "cleanProjectFolders", "roots": ["D:\\code"], "projectTypes": ["node"] }]
    }"#;

    #[test]
    fn dont_ask_is_written_only_when_set() {
        let mut recipe = Recipe::from_json(DOC_EXAMPLE).unwrap();
        recipe.when = vec![Trigger::Shortcut {
            keys: "Win+Ctrl+Alt+S".into(),
            dont_ask: false,
        }];
        let json = recipe.to_json().unwrap();
        assert!(json.contains(r#""type": "shortcut""#) && !json.contains("dontAsk"));
        assert!(!recipe.shortcut_dont_ask());

        recipe.when = vec![Trigger::Shortcut {
            keys: "Win+Ctrl+Alt+S".into(),
            dont_ask: true,
        }];
        let json = recipe.to_json().unwrap();
        assert!(json.contains(r#""dontAsk": true"#));
        let read = Recipe::from_json(&json).unwrap();
        assert!(read.shortcut_dont_ask());
        assert_eq!(read.shortcut().unwrap().to_string(), "Win+Ctrl+Alt+S");
    }

    #[test]
    fn reads_the_doc_example() {
        let recipe = Recipe::from_json(DOC_EXAMPLE).unwrap();
        assert_eq!(recipe.name, "Clean old node_modules");
        assert_eq!(
            recipe.when,
            vec![Trigger::Schedule(Schedule {
                repeat: Repeat::Weekly,
                days: vec![Weekday::Sun],
                time: "21:00".into(),
                catch_up: true,
            })]
        );
        assert_eq!(recipe.conditions, vec![Condition::ProjectNotChangedFor { days: 14 }]);
        assert_eq!(recipe.steps.len(), 1);
        let step = &recipe.steps[0];
        assert_eq!(step.kind, "cleanProjectFolders");
        assert_eq!(step.params["roots"], serde_json::json!(["D:\\code"]));
        assert_eq!(step.params["projectTypes"], serde_json::json!(["node"]));
    }

    #[test]
    fn round_trips_through_json() {
        let recipe = Recipe::from_json(DOC_EXAMPLE).unwrap();
        let again = Recipe::from_json(&recipe.to_json().unwrap()).unwrap();
        assert_eq!(recipe, again);
    }

    #[test]
    fn refuses_a_newer_format() {
        let text = DOC_EXAMPLE.replace("\"format\": 1", "\"format\": 99");
        assert!(matches!(
            Recipe::from_json(&text),
            Err(RecipeError::TooNew { found: 99 })
        ));
    }

    #[test]
    fn refuses_a_bad_time() {
        let text = DOC_EXAMPLE.replace("21:00", "25:00");
        assert!(matches!(Recipe::from_json(&text), Err(RecipeError::BadTime(_))));
    }

    #[test]
    fn weekly_needs_a_day() {
        let text = DOC_EXAMPLE.replace(r#""days": ["sun"], "#, "");
        assert!(matches!(Recipe::from_json(&text), Err(RecipeError::NoDays)));
    }

    #[test]
    fn reads_clock_times() {
        assert_eq!(clock_time("21:00"), Some((21, 0)));
        assert_eq!(clock_time("07:05"), Some((7, 5)));
        for bad in ["24:00", "7:05", "12:60", "noon", "12:3a"] {
            assert_eq!(clock_time(bad), None, "{bad}");
        }
    }

    #[test]
    fn needs_something_to_do() {
        let text = DOC_EXAMPLE.replace(
            r#"[{ "type": "cleanProjectFolders", "roots": ["D:\\code"], "projectTypes": ["node"] }]"#,
            "[]",
        );
        assert!(matches!(Recipe::from_json(&text), Err(RecipeError::NoAction)));
    }

    #[test]
    fn missing_if_and_enabled_are_fine() {
        let recipe = Recipe::from_json(
            r#"{ "format": 1, "name": "Clear Temp", "when": [{ "type": "startup" }], "do": [{ "type": "clearTemp" }] }"#,
        )
        .unwrap();
        assert!(recipe.enabled);
        assert!(recipe.conditions.is_empty());
    }
}
