//! Which tasks should run now: on a schedule, or because the PC just started.

use handyman_scheduler::check;
use handyman_store::{Store, Timestamp};
use handyman_tasks::{Recipe, Trigger};
use jiff::ZonedDateTime;

use crate::{Result, StartedBy};

/// A task to run now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DueTask {
    pub task_id: i64,
    pub started_by: StartedBy,
    /// It came due while the PC was off or asleep, and is catching up.
    pub missed: bool,
}

/// Checks every task's schedule against the clock and returns the ones to run now.
///
/// Each task remembers when it was last checked, so each time it came due is seen once,
/// and a PC that was off catches up when it starts. Tasks that are off are checked too,
/// without running, so turning one on doesn't run it for times it was off.
pub fn due_tasks(store: &Store, now: &ZonedDateTime) -> Result<Vec<DueTask>> {
    let mut due = Vec::new();
    for task in store.tasks()? {
        let Ok(recipe) = Recipe::from_json(&task.recipe) else {
            continue;
        };
        let mut schedules = recipe.when.iter().filter_map(|trigger| match trigger {
            Trigger::Schedule(schedule) => Some(schedule),
            _ => None,
        });
        let since = task
            .last_checked_at
            .unwrap_or(task.created_at)
            .to_zoned_datetime(now.time_zone().clone());
        let run = schedules.find_map(|schedule| {
            let when = check(schedule, &since, now);
            when.should_run()
                .then_some(matches!(when, handyman_scheduler::Due::Missed { .. }))
        });
        if recipe
            .when
            .iter()
            .any(|trigger| matches!(trigger, Trigger::Schedule(_)))
        {
            store.set_last_checked(task.id, now.timestamp())?;
        }
        if let Some(missed) = run.filter(|_| task.enabled) {
            due.push(DueTask {
                task_id: task.id,
                started_by: StartedBy::Schedule,
                missed,
            });
        }
    }
    Ok(due)
}

const STARTUP_KEY: &str = "startup.lastRunAt";

/// The tasks that run when the PC starts, unless they already ran since it started.
/// Quitting and reopening Handyman doesn't run them again; restarting the PC does.
pub fn startup_tasks(store: &Store, booted_at: Timestamp, now: Timestamp) -> Result<Vec<DueTask>> {
    let last_run = store
        .setting(STARTUP_KEY)?
        .and_then(|text| text.parse::<Timestamp>().ok());
    if last_run.is_some_and(|last_run| last_run >= booted_at) {
        return Ok(Vec::new());
    }
    store.set_setting(STARTUP_KEY, &now.to_string())?;
    Ok(store
        .tasks()?
        .into_iter()
        .filter(|task| task.enabled)
        .filter(|task| Recipe::from_json(&task.recipe).is_ok_and(|recipe| recipe.when.contains(&Trigger::Startup)))
        .map(|task| DueTask {
            task_id: task.id,
            started_by: StartedBy::Startup,
            missed: false,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save_task;
    use crate::testing::*;
    use handyman_tasks::{Repeat, Schedule};

    fn local(text: &str) -> ZonedDateTime {
        format!("{text}[Europe/London]").parse().unwrap()
    }

    fn daily_at(time: &str) -> Recipe {
        let mut recipe = delete_files_recipe("C:\\a");
        recipe.when = vec![Trigger::Schedule(Schedule {
            repeat: Repeat::Daily,
            days: vec![],
            time: time.into(),
            catch_up: true,
        })];
        recipe
    }

    #[test]
    fn a_daily_task_comes_due_once() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        let created = local("2026-12-09T09:00").timestamp();
        let task = save_task(&store, &registry, None, &daily_at("18:00"), created).unwrap();

        assert_eq!(due_tasks(&store, &local("2026-12-09T17:59:40")).unwrap(), []);
        let due = due_tasks(&store, &local("2026-12-09T18:00:10")).unwrap();
        assert_eq!(
            due,
            [DueTask {
                task_id: task.id,
                started_by: StartedBy::Schedule,
                missed: false
            }]
        );
        assert_eq!(due_tasks(&store, &local("2026-12-09T18:00:40")).unwrap(), []);
    }

    #[test]
    fn catches_up_after_the_pc_was_off() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        save_task(
            &store,
            &registry,
            None,
            &daily_at("18:00"),
            local("2026-12-09T09:00").timestamp(),
        )
        .unwrap();
        let due = due_tasks(&store, &local("2026-12-12T08:30")).unwrap();
        assert_eq!(due.len(), 1);
        assert!(due[0].missed);
    }

    #[test]
    fn a_task_that_was_off_does_not_catch_up_when_turned_on() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        let mut recipe = daily_at("18:00");
        recipe.enabled = false;
        let task = save_task(&store, &registry, None, &recipe, local("2026-12-09T09:00").timestamp()).unwrap();
        assert_eq!(due_tasks(&store, &local("2026-12-10T08:00")).unwrap(), []);
        crate::set_task_enabled(&store, task.id, true, local("2026-12-10T08:01").timestamp()).unwrap();
        assert_eq!(due_tasks(&store, &local("2026-12-10T08:02")).unwrap(), []);
    }

    #[test]
    fn startup_tasks_run_once_per_pc_start() {
        let (store, registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        let mut recipe = delete_files_recipe("C:\\a");
        recipe.when = vec![Trigger::Startup];
        save_task(&store, &registry, None, &recipe, now()).unwrap();
        save_task(&store, &registry, None, &delete_files_recipe("C:\\b"), now()).unwrap();

        let boot: Timestamp = "2026-12-09T08:00:00Z".parse().unwrap();
        assert_eq!(
            startup_tasks(&store, boot, "2026-12-09T08:01:00Z".parse().unwrap())
                .unwrap()
                .len(),
            1
        );
        // Handyman reopened, same PC start.
        assert_eq!(
            startup_tasks(&store, boot, "2026-12-09T12:00:00Z".parse().unwrap()).unwrap(),
            []
        );
        // The PC restarted.
        let next_boot: Timestamp = "2026-12-10T08:00:00Z".parse().unwrap();
        assert_eq!(
            startup_tasks(&store, next_boot, "2026-12-10T08:01:00Z".parse().unwrap())
                .unwrap()
                .len(),
            1
        );
    }
}
