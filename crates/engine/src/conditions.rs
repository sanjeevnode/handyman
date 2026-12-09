//! The "If" part of a task: plugged in, idle, low on space.

use handyman_tasks::Condition;

/// Facts about the PC that conditions depend on. The app reads them from Windows; tests
/// make them up. `None` means "can't tell", and a condition that can't be checked
/// doesn't hold a task back.
pub trait Machine: Send + Sync {
    /// Whether the PC runs on mains power. Desktops always do.
    fn plugged_in(&self) -> Option<bool>;
    /// Minutes since the last key press or mouse move.
    fn idle_minutes(&self) -> Option<u32>;
    /// Free space on a drive such as "C:", in bytes.
    fn free_bytes(&self, drive: &str) -> Option<u64>;
}

const GB: u64 = 1024 * 1024 * 1024;

/// The first condition that isn't met, in plain words for the activity log, or `None`
/// when the task can run. Filters such as "project not changed for 14 days" aren't
/// checked here: the step applies them to each item.
pub fn unmet_condition(conditions: &[Condition], machine: &dyn Machine) -> Option<String> {
    conditions.iter().find_map(|condition| match condition {
        Condition::PluggedIn => (machine.plugged_in() == Some(false))
            .then(|| "The PC was on battery. This task only runs when it's plugged in.".to_string()),
        Condition::IdleFor { minutes } => machine
            .idle_minutes()
            .filter(|idle| idle < minutes)
            .map(|_| format!("The PC was in use. This task only runs after {minutes} idle minutes.")),
        Condition::FreeSpaceBelow { drive, gb } => machine
            .free_bytes(drive)
            .filter(|free| *free >= u64::from(*gb) * GB)
            .map(|free| {
                format!(
                    "{drive} had {} GB free, not below {gb} GB, so there was no need.",
                    free / GB
                )
            }),
        Condition::ProjectNotChangedFor { .. } => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeMachine;

    #[test]
    fn each_condition() {
        let machine = FakeMachine {
            plugged_in: Some(false),
            idle_minutes: Some(3),
            free_gb: Some(50),
        };
        let met = |condition: Condition| unmet_condition(&[condition], &machine).is_none();
        assert!(!met(Condition::PluggedIn));
        assert!(!met(Condition::IdleFor { minutes: 10 }));
        assert!(met(Condition::IdleFor { minutes: 2 }));
        assert!(!met(Condition::FreeSpaceBelow {
            drive: "C:".into(),
            gb: 20
        }));
        assert!(met(Condition::FreeSpaceBelow {
            drive: "C:".into(),
            gb: 80
        }));
        assert!(met(Condition::ProjectNotChangedFor { days: 14 }));
    }

    #[test]
    fn what_cannot_be_checked_does_not_hold_a_task_back() {
        let machine = FakeMachine {
            plugged_in: None,
            idle_minutes: None,
            free_gb: None,
        };
        let all = [
            Condition::PluggedIn,
            Condition::IdleFor { minutes: 10 },
            Condition::FreeSpaceBelow {
                drive: "C:".into(),
                gb: 20,
            },
        ];
        assert_eq!(unmet_condition(&all, &machine), None);
    }
}
