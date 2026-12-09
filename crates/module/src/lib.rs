//! The contract every Handyman module fills in, and the registry that holds them.
//!
//! A module is one feature area: Cleaning, Developer cleaning, Organising, Power and apps,
//! SSH, Custom tasks or Keyboard shortcuts. Each lives in its own crate under `modules/`,
//! describes itself with [`ModuleInfo`], lists the action types it owns with
//! [`ActionInfo`], and checks the settings of its own steps. The core never needs to know
//! a module's actions, so adding or removing a module touches only `modules/all`.
//!
//! Each module can be turned off in Settings. Its screens and tray items then hide, and
//! tasks that use its actions don't run.
//!
//! When a task runs, the engine asks the owning module to [`Module::plan`] each step
//! (look, change nothing) and then to [`Module::act`] on the plan. See [`work`].

use handyman_tasks::{Recipe, Step};
use serde::Serialize;
use serde::de::DeserializeOwned;

pub mod work;

pub use handyman_safety::NeverTouch;
pub use work::{
    AppLists, Change, ItemOutcome, OwnFiles, PlanItem, Prompt, SkippedItem, StepPlan, StopFlag, Stuck, Unseen,
    WorkContext,
};

/// A step that runs before another, such as "Clear Temp folder" before a shut down.
#[derive(Debug, Clone, PartialEq)]
pub struct LeadIn {
    pub step: Step,
    /// If it fails or is cancelled, the step after it doesn't run. Otherwise a failure is
    /// logged and the step runs anyway.
    pub must_finish: bool,
}

/// Which release an action ships in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Release {
    #[serde(rename = "v1")]
    V1,
    #[serde(rename = "v1.1")]
    V1_1,
}

/// What must happen before an action changes anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Guard {
    /// Nothing: it changes nothing that can't be undone at once (sleep, lock).
    None,
    /// It deletes or moves files: its first run, and any big change, shows a preview.
    Preview,
    /// It ends your work (shut down, close everything): a confirmation box or countdown first.
    Confirm,
}

/// A module's name card.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleInfo {
    /// Stable id, used in settings and by the interface. Lowercase with dashes.
    pub id: &'static str,
    /// What people see, such as "Developer cleaning".
    pub name: &'static str,
    /// One plain sentence about what it does.
    pub summary: &'static str,
    /// Whether it is on before the user changes anything.
    pub on_by_default: bool,
    /// The build plan phase that makes it work.
    pub phase: u8,
}

/// One action a module owns. `kind` is the step type used in recipes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionInfo {
    pub kind: &'static str,
    pub name: &'static str,
    pub release: Release,
    pub guard: Guard,
    pub needs_admin: bool,
    /// It runs whatever the step says, such as a command. A task with it that comes from
    /// a file (an imported recipe or a restored backup) stays off until the user turns it
    /// on after a look.
    pub runs_code: bool,
}

impl ActionInfo {
    /// A v1 action that doesn't need admin rights.
    pub const fn new(kind: &'static str, name: &'static str, guard: Guard) -> Self {
        ActionInfo {
            kind,
            name,
            release: Release::V1,
            guard,
            needs_admin: false,
            runs_code: false,
        }
    }

    /// Marks it as coming in v1.1.
    pub const fn later(mut self) -> Self {
        self.release = Release::V1_1;
        self
    }

    /// Marks it as needing a Windows permission prompt.
    pub const fn admin(mut self) -> Self {
        self.needs_admin = true;
        self
    }

    /// Marks it as running what the step says. See [`ActionInfo::runs_code`].
    pub const fn runs_code(mut self) -> Self {
        self.runs_code = true;
        self
    }
}

/// What every module provides.
pub trait Module: Send + Sync {
    fn info(&self) -> ModuleInfo;

    /// The actions this module owns. Empty for modules that only add screens or services.
    fn actions(&self) -> &'static [ActionInfo];

    /// The ready-made tasks this module offers, made with [`Recipe::ready_made`]. Each is
    /// made once, the first time Handyman starts with this module, and starts off, unless
    /// it can only ask first (a shortcut that opens the confirmation box).
    fn ready_made(&self) -> Vec<Recipe> {
        Vec::new()
    }

    /// Checks one step's settings. Only called with a kind from [`Module::actions`].
    /// The message is shown to the user, so write it as a plain sentence.
    fn check_step(&self, step: &Step) -> Result<(), String>;

    /// Steps to run first, from this module or another, such as "Clear Temp folder"
    /// before a shut down. Each is planned and run as a step of its own. One whose module
    /// is off, or that the task already has before this step, is left out.
    fn lead_ins(&self, step: &Step) -> Vec<LeadIn> {
        let _ = step;
        Vec::new()
    }

    /// Values worth offering for one setting of an action, such as the folders on this
    /// PC that hold projects. The task screen shows them next to the setting.
    fn suggestions(&self, kind: &str, setting: &str) -> Vec<String> {
        let _ = (kind, setting);
        Vec::new()
    }

    /// Works out what a step would change, without changing anything. Only called with
    /// a step that passed [`Module::check_step`]. Error messages are shown as they are, so
    /// write each as a plain sentence that says what failed, such as "Couldn't read the
    /// Temp folder: access is denied." Safety rules (never-touch areas, links,
    /// cloud files, files in use) apply here: anything refused goes in `skipped`.
    ///
    /// Until a module's phase builds this, it says so.
    fn plan(&self, step: &Step, cx: &WorkContext<'_>) -> Result<StepPlan, String> {
        let _ = cx;
        Err(not_built_yet(self, step))
    }

    /// Carries out a plan, item by item, calling `report` with each item's index in
    /// `items` and how it went. Check `cx.stop` between items and return early when it is
    /// set. Each item is checked again before it is changed: if it changed since the
    /// plan, or is now in a never-touch area, it is skipped. An `Err` means the whole
    /// step failed.
    fn act(
        &self,
        step: &Step,
        items: &[PlanItem],
        cx: &WorkContext<'_>,
        report: &mut dyn FnMut(usize, ItemOutcome),
    ) -> Result<(), String> {
        let _ = (items, cx, report);
        Err(not_built_yet(self, step))
    }
}

/// The message for an action whose module's phase hasn't built it yet.
fn not_built_yet<M: Module + ?Sized>(module: &M, step: &Step) -> String {
    let name = module
        .actions()
        .iter()
        .find(|action| action.kind == step.kind)
        .map_or(step.kind.as_str(), |action| action.name);
    format!(
        "\"{name}\" isn't built yet. It comes in phase {} of the build plan.",
        module.info().phase
    )
}

/// Reads a step's settings into an action's settings type, with a readable error.
/// Use `#[serde(rename_all = "camelCase", deny_unknown_fields)]` on the type, so typos are caught.
pub fn settings<T: DeserializeOwned>(step: &Step) -> Result<T, String> {
    serde_json::from_value(serde_json::Value::Object(step.params.clone()))
        .map_err(|err| format!("The settings for \"{}\" aren't right: {err}.", step.kind))
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum RegistryError {
    #[error("two modules use the id \"{0}\"")]
    DuplicateModule(String),
    #[error("the action \"{kind}\" is claimed by both \"{first}\" and \"{second}\"")]
    DuplicateAction {
        kind: String,
        first: String,
        second: String,
    },
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum StepError {
    #[error("No module offers \"{0}\". It may come from a newer version of Handyman.")]
    Unknown(String),
    #[error("\"{action}\" is part of {module}, which is turned off in Settings.")]
    ModuleOff { action: String, module: String },
    #[error("{0}")]
    BadSettings(String),
}

/// All modules in this build, checked so that no two claim the same id or action.
pub struct Registry {
    modules: Vec<Box<dyn Module>>,
}

impl Registry {
    pub fn new(modules: Vec<Box<dyn Module>>) -> Result<Self, RegistryError> {
        let mut seen_modules: Vec<&str> = Vec::new();
        let mut seen_actions: Vec<(&str, &str)> = Vec::new();
        for module in &modules {
            let id = module.info().id;
            if seen_modules.contains(&id) {
                return Err(RegistryError::DuplicateModule(id.to_string()));
            }
            seen_modules.push(id);
            for action in module.actions() {
                if let Some((_, first)) = seen_actions.iter().find(|(kind, _)| *kind == action.kind) {
                    return Err(RegistryError::DuplicateAction {
                        kind: action.kind.to_string(),
                        first: first.to_string(),
                        second: id.to_string(),
                    });
                }
                seen_actions.push((action.kind, id));
            }
        }
        Ok(Registry { modules })
    }

    /// Every module, in the order given.
    pub fn modules(&self) -> impl Iterator<Item = &dyn Module> {
        self.modules.iter().map(|module| module.as_ref())
    }

    /// Every module's ready-made tasks, in module order.
    pub fn ready_made(&self) -> Vec<Recipe> {
        self.modules().flat_map(|module| module.ready_made()).collect()
    }

    /// The module with this id.
    pub fn get(&self, id: &str) -> Option<&dyn Module> {
        self.modules().find(|module| module.info().id == id)
    }

    /// The module that owns an action type.
    pub fn owner_of(&self, kind: &str) -> Option<&dyn Module> {
        self.modules()
            .find(|module| module.actions().iter().any(|action| action.kind == kind))
    }

    /// Values worth offering for one setting of an action, from the module that owns it.
    pub fn suggestions(&self, kind: &str, setting: &str) -> Vec<String> {
        self.owner_of(kind)
            .map(|module| module.suggestions(kind, setting))
            .unwrap_or_default()
    }

    /// The details of an action type.
    pub fn action(&self, kind: &str) -> Option<&'static ActionInfo> {
        self.modules()
            .flat_map(|module| module.actions().iter())
            .find(|action| action.kind == kind)
    }

    /// Checks one step: some module owns it, that module is on, and the settings are right.
    pub fn check_step(&self, step: &Step, is_on: impl Fn(&str) -> bool) -> Result<(), StepError> {
        let module = self
            .owner_of(&step.kind)
            .ok_or_else(|| StepError::Unknown(step.kind.clone()))?;
        let info = module.info();
        if !is_on(info.id) {
            return Err(StepError::ModuleOff {
                action: step.kind.clone(),
                module: info.name.to_string(),
            });
        }
        module.check_step(step).map_err(StepError::BadSettings)
    }

    /// Checks every step of a recipe.
    pub fn check_recipe(&self, recipe: &Recipe, is_on: impl Fn(&str) -> bool) -> Result<(), StepError> {
        recipe.steps.iter().try_for_each(|step| self.check_step(step, &is_on))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        id: &'static str,
        actions: &'static [ActionInfo],
    }

    impl Module for Fake {
        fn info(&self) -> ModuleInfo {
            ModuleInfo {
                id: self.id,
                name: "Fake module",
                summary: "For tests.",
                on_by_default: true,
                phase: 0,
            }
        }
        fn actions(&self) -> &'static [ActionInfo] {
            self.actions
        }
        fn check_step(&self, step: &Step) -> Result<(), String> {
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase", deny_unknown_fields)]
            struct Wait {
                #[allow(dead_code)]
                seconds: u32,
            }
            settings::<Wait>(step).map(|_| ())
        }
    }

    const WAIT: &[ActionInfo] = &[ActionInfo::new("wait", "Wait", Guard::None)];

    fn step(json: &str) -> Step {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn refuses_two_modules_with_one_id() {
        let result = Registry::new(vec![
            Box::new(Fake { id: "a", actions: &[] }),
            Box::new(Fake { id: "a", actions: &[] }),
        ]);
        assert_eq!(result.err(), Some(RegistryError::DuplicateModule("a".into())));
    }

    #[test]
    fn refuses_two_modules_claiming_one_action() {
        let result = Registry::new(vec![
            Box::new(Fake { id: "a", actions: WAIT }),
            Box::new(Fake { id: "b", actions: WAIT }),
        ]);
        assert!(matches!(result, Err(RegistryError::DuplicateAction { .. })));
    }

    #[test]
    fn checks_steps_through_the_owning_module() {
        let registry = Registry::new(vec![Box::new(Fake { id: "a", actions: WAIT })]).unwrap();
        let on = |_: &str| true;
        assert_eq!(registry.check_step(&step(r#"{"type":"wait","seconds":5}"#), on), Ok(()));
        assert!(matches!(
            registry.check_step(&step(r#"{"type":"wait","secs":5}"#), on),
            Err(StepError::BadSettings(_))
        ));
        assert_eq!(
            registry.check_step(&step(r#"{"type":"fly"}"#), on),
            Err(StepError::Unknown("fly".into()))
        );
    }

    #[test]
    fn a_step_from_a_module_that_is_off_is_refused() {
        let registry = Registry::new(vec![Box::new(Fake { id: "a", actions: WAIT })]).unwrap();
        assert!(matches!(
            registry.check_step(&step(r#"{"type":"wait","seconds":5}"#), |_| false),
            Err(StepError::ModuleOff { .. })
        ));
    }

    #[test]
    fn plan_and_act_say_when_they_are_not_built_yet() {
        let fake = Fake { id: "a", actions: WAIT };
        let wait = step(r#"{"type":"wait","seconds":5}"#);
        let stop = StopFlag::new();
        let never_touch = NeverTouch::empty();
        let cx = WorkContext {
            stop: &stop,
            conditions: &[],
            never_touch: &never_touch,
            now: jiff::Timestamp::UNIX_EPOCH,
            apps: &AppLists::default(),
            own_files: OwnFiles::default(),
            prompt: &Unseen,
        };
        assert_eq!(
            fake.plan(&wait, &cx),
            Err("\"Wait\" isn't built yet. It comes in phase 0 of the build plan.".into())
        );
        assert!(fake.act(&wait, &[], &cx, &mut |_, _| {}).is_err());
    }

    #[test]
    fn builders_set_release_and_admin() {
        let later = ActionInfo::new("x", "X", Guard::Preview).later().admin();
        assert_eq!(later.release, Release::V1_1);
        assert!(later.needs_admin);
    }
}
