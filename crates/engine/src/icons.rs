//! Shortcut icons for tasks, on the desktop and in the Start menu, where they can be
//! pinned to the taskbar. Each starts Handyman with [`RUN_TASK`], the task's id and the
//! second the task was made: the copy already running runs the task in the background,
//! like its keyboard shortcut, and the window doesn't open.
//!
//! The second is there because SQLite can give a deleted task's id to a new one. A copy
//! pinned to the taskbar outlives its task, and must not run the new task by mistake.
//!
//! Handyman remembers the icons it made, so that renaming a task renames its icons and
//! deleting the task removes them. The list belongs to this PC: backups leave it out.

use serde::{Deserialize, Serialize};

use handyman_store::{Store, TaskRow};

use crate::Result;
use crate::share::safe_file_name;

/// The setting that lists the icons Handyman made.
pub const ICONS: &str = "tasks.icons";

/// The argument an icon starts Handyman with, followed by the task's id.
pub const RUN_TASK: &str = "--run-task";

/// The Start menu folder the icons go in, under the user's Programs.
pub const START_MENU_FOLDER: &str = "Handyman tasks";

/// Where an icon is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    Desktop,
    StartMenu,
}

/// An icon Handyman made for a task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Icon {
    pub task_id: i64,
    /// The second its task was made, which tells it from a later task with the same id.
    pub made: i64,
    pub place: Place,
    /// The `.lnk` file.
    pub path: String,
    /// The task's name when the icon was made, which is the file's name.
    pub name: String,
}

/// The icons Handyman made. A list that can't be read counts as empty: the icons stay
/// where they are, and only stop following their tasks.
pub fn icons(store: &Store) -> Result<Vec<Icon>> {
    Ok(store
        .setting(ICONS)?
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default())
}

/// Saves the list of icons.
pub fn set_icons(store: &Store, icons: &[Icon]) -> Result<()> {
    if icons.is_empty() {
        store.remove_setting(ICONS)?;
    } else {
        let json = serde_json::to_string(icons).expect("icons are plain data");
        store.set_setting(ICONS, &json)?;
    }
    Ok(())
}

/// Which task an icon runs: its id, and the second it was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconTask {
    pub task_id: i64,
    pub made: i64,
}

impl IconTask {
    pub fn of(task: &TaskRow) -> Self {
        IconTask {
            task_id: task.id,
            made: task.created_at.as_second(),
        }
    }

    /// Whether `task` is the task the icon was made for, and not a later one that was
    /// given the same id.
    pub fn is(&self, task: &TaskRow) -> bool {
        *self == IconTask::of(task)
    }
}

/// The arguments an icon starts Handyman with.
pub fn run_arguments(task: IconTask) -> String {
    format!("{RUN_TASK} {} {}", task.task_id, task.made)
}

/// The task an icon asked to run, from Handyman's arguments.
pub fn task_to_run<S: AsRef<str>>(args: &[S]) -> Option<IconTask> {
    let at = args.iter().position(|arg| arg.as_ref() == RUN_TASK)?;
    let number = |n: usize| args.get(at + n)?.as_ref().parse::<i64>().ok();
    Some(IconTask {
        task_id: number(1).filter(|id| *id > 0)?,
        made: number(2)?,
    })
}

/// The icon's file name for a task, such as "Clear Temp folder.lnk". The second icon of
/// that name in a folder is "… (2).lnk", and so on.
pub fn icon_file_name(task_name: &str, nth: usize) -> String {
    let name = safe_file_name(task_name);
    if nth <= 1 {
        format!("{name}.lnk")
    } else {
        format!("{name} ({nth}).lnk")
    }
}

/// The id Windows' taskbar knows an icon by. Each task has its own, so two pinned tasks
/// are two buttons, and neither is taken for Handyman's own window. The second the task
/// was made is part of it, so a later task given a deleted task's id isn't grouped with
/// the deleted task's pinned copy.
pub fn taskbar_id(app_id: &str, task: IconTask) -> String {
    format!("{app_id}.task.{}.{}", task.task_id, task.made)
}

/// What to do about one icon after the tasks changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IconChange {
    /// Its task was deleted, or it is a spare left over from a rename: delete the icon.
    Remove(Icon),
    /// Its task was renamed: make it again under the new name.
    Rename { icon: Icon, name: String },
}

/// What the icons need after the tasks changed. A task with the icon's id but made at
/// another time is a new task, and the icon's task is gone. A task has one icon in each
/// place: others there are spares left by a rename that couldn't delete the old file,
/// and go. The one kept is the one under the task's name, else the newest, which is the
/// last in the list.
pub fn icon_changes(icons: &[Icon], tasks: &[TaskRow]) -> Vec<IconChange> {
    icons
        .iter()
        .enumerate()
        .filter_map(|(at, icon)| {
            let mine = IconTask {
                task_id: icon.task_id,
                made: icon.made,
            };
            let Some(task) = tasks.iter().find(|task| mine.is(task)) else {
                return Some(IconChange::Remove(icon.clone()));
            };
            let name = task.name.trim();
            let together: Vec<usize> = icons
                .iter()
                .enumerate()
                .filter(|(_, other)| {
                    other.task_id == icon.task_id && other.made == icon.made && other.place == icon.place
                })
                .map(|(at, _)| at)
                .collect();
            let kept = together
                .iter()
                .copied()
                .find(|&at| icons[at].name == name)
                .or(together.last().copied());
            if kept != Some(at) {
                Some(IconChange::Remove(icon.clone()))
            } else if icon.name != name {
                Some(IconChange::Rename {
                    icon: icon.clone(),
                    name: name.to_string(),
                })
            } else {
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

    fn icon(task: &TaskRow, place: Place, name: &str) -> Icon {
        Icon {
            task_id: task.id,
            made: task.created_at.as_second(),
            place,
            path: format!("C:\\Users\\me\\Desktop\\{name}.lnk"),
            name: name.into(),
        }
    }

    fn task(id: i64, name: &str, made: i64) -> TaskRow {
        let at = handyman_store::Timestamp::from_second(made).unwrap();
        TaskRow {
            id,
            name: name.into(),
            enabled: true,
            recipe: "{}".into(),
            created_at: at,
            updated_at: at,
            preview_approved_at: None,
            last_checked_at: None,
        }
    }

    #[test]
    fn the_task_comes_from_the_arguments() {
        let seven = IconTask {
            task_id: 7,
            made: 1_765_000_000,
        };
        let arguments = run_arguments(seven);
        assert_eq!(arguments, "--run-task 7 1765000000");
        let split: Vec<&str> = arguments.split(' ').collect();
        assert_eq!(task_to_run(&split), Some(seven));
        let with_program = ["C:\\handyman.exe", "--run-task", "7", "1765000000"];
        assert_eq!(task_to_run(&with_program), Some(seven));

        assert_eq!(task_to_run(&["--autostart"]), None);
        assert_eq!(task_to_run(&["--run-task"]), None);
        assert_eq!(
            task_to_run(&["--run-task", "7"]),
            None,
            "an icon always says when its task was made"
        );
        assert_eq!(task_to_run(&["--run-task", "twelve", "1"]), None);
        assert_eq!(task_to_run(&["--run-task", "0", "1"]), None);
        assert_eq!(task_to_run(&["--run-task", "-4", "1"]), None);
        assert_eq!(
            task_to_run(&[arguments.as_str()]),
            None,
            "one argument with spaces isn't three"
        );
    }

    #[test]
    fn a_new_task_with_an_old_id_isnt_the_icons_task() {
        let old = task(7, "Clear Temp folder", 1_765_000_000);
        let new = task(7, "Shut down", 1_765_000_900);
        let icon = IconTask::of(&old);
        assert!(icon.is(&old));
        assert!(!icon.is(&new));
    }

    #[test]
    fn icon_names_are_safe_and_numbered() {
        assert_eq!(icon_file_name("Clear Temp folder", 1), "Clear Temp folder.lnk");
        assert_eq!(icon_file_name("Clear Temp folder", 2), "Clear Temp folder (2).lnk");
        assert_eq!(icon_file_name("Back up: D:\\code?", 1), "Back up D code.lnk");
        assert_eq!(icon_file_name("con", 1), "Task con.lnk");
        assert_eq!(icon_file_name("nul.old", 1), "Task nul.old.lnk");
        let four = IconTask {
            task_id: 4,
            made: 1_765_000_000,
        };
        assert_eq!(
            taskbar_id("com.sanjeevnode.handyman", four),
            "com.sanjeevnode.handyman.task.4.1765000000"
        );
    }

    #[test]
    fn deleted_tasks_lose_their_icons_and_renamed_ones_follow() {
        let temp = task(1, "Clear Temp folder", 100);
        let shut_down = task(2, "Shut down", 200);
        let tidy = task(3, "Tidy Downloads", 300);
        let replaced = task(4, "Old task", 400);
        let icons = vec![
            icon(&temp, Place::Desktop, "Clear Temp folder"),
            icon(&temp, Place::StartMenu, "Clear Temp folder"),
            icon(&shut_down, Place::Desktop, "Shut down"),
            icon(&tidy, Place::Desktop, "Tidy Downloads"),
            icon(&replaced, Place::Desktop, "Old task"),
        ];
        let tasks = vec![
            temp.clone(),
            task(3, "Tidy my Downloads ", 300),
            // A new task was given the deleted task's id.
            task(4, "Old task", 450),
        ];
        assert_eq!(
            icon_changes(&icons, &tasks),
            vec![
                IconChange::Remove(icons[2].clone()),
                IconChange::Rename {
                    icon: icons[3].clone(),
                    name: "Tidy my Downloads".into(),
                },
                IconChange::Remove(icons[4].clone()),
            ]
        );

        // A rename that couldn't delete the old file left a spare beside the new one.
        let spare = vec![
            icon(&temp, Place::Desktop, "Old name"),
            icon(&temp, Place::Desktop, "Clear Temp folder"),
            icon(&temp, Place::StartMenu, "Old name"),
        ];
        assert_eq!(
            icon_changes(&spare, &tasks),
            vec![
                IconChange::Remove(spare[0].clone()),
                IconChange::Rename {
                    icon: spare[2].clone(),
                    name: "Clear Temp folder".into(),
                },
            ]
        );

        // Renamed again before the spare went: the newest is renamed, the spare goes.
        let twice = vec![icon(&temp, Place::Desktop, "A"), icon(&temp, Place::Desktop, "B")];
        assert_eq!(
            icon_changes(&twice, &tasks),
            vec![
                IconChange::Remove(twice[0].clone()),
                IconChange::Rename {
                    icon: twice[1].clone(),
                    name: "Clear Temp folder".into(),
                },
            ]
        );
    }

    #[test]
    fn the_list_is_kept_and_cleared() {
        let (store, _registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        assert!(icons(&store).unwrap().is_empty());
        let a = task(1, "A", 100);
        let list = vec![icon(&a, Place::Desktop, "A"), icon(&a, Place::StartMenu, "A")];
        set_icons(&store, &list).unwrap();
        assert_eq!(icons(&store).unwrap(), list);
        set_icons(&store, &[]).unwrap();
        assert_eq!(store.setting(ICONS).unwrap(), None);
        store.set_setting(ICONS, "not json").unwrap();
        assert!(icons(&store).unwrap().is_empty());
    }
}
