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
    Schedule {
        repeat: Repeat,
        #[serde(default)]
        days: Vec<Weekday>,
        /// 24-hour local time, such as "21:00".
        time: String,
    },
    /// A new file arrives in a folder.
    NewFile { folder: String },
    /// A global keyboard shortcut, such as "Win+Ctrl+Alt+1".
    Shortcut { keys: String },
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
}

impl Recipe {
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
            if let Trigger::Schedule { time, .. } = trigger
                && !is_clock_time(time)
            {
                return Err(RecipeError::BadTime(time.clone()));
            }
        }
        Ok(())
    }
}

fn is_clock_time(text: &str) -> bool {
    let Some((hours, minutes)) = text.split_once(':') else {
        return false;
    };
    let two_digits = |part: &str| part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit());
    two_digits(hours)
        && two_digits(minutes)
        && hours.parse::<u8>().is_ok_and(|h| h < 24)
        && minutes.parse::<u8>().is_ok_and(|m| m < 60)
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
    fn reads_the_doc_example() {
        let recipe = Recipe::from_json(DOC_EXAMPLE).unwrap();
        assert_eq!(recipe.name, "Clean old node_modules");
        assert_eq!(
            recipe.when,
            vec![Trigger::Schedule {
                repeat: Repeat::Weekly,
                days: vec![Weekday::Sun],
                time: "21:00".into()
            }]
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
