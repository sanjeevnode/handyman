//! Shortcut icons for tasks, on the desktop and in the Start menu, where they can be
//! pinned to the taskbar. Each starts Handyman with [`RUN_TASK`] and the task's id: the
//! copy already running runs the task in the background, like its keyboard shortcut,
//! and the window doesn't open.
//!
//! Handyman remembers the icons it made, so that renaming a task renames its icons and
//! deleting the task removes them. The list belongs to this PC: backups leave it out.

use serde::{Deserialize, Serialize};

use handyman_store::Store;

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

/// The arguments an icon starts Handyman with.
pub fn run_arguments(task_id: i64) -> String {
    format!("{RUN_TASK} {task_id}")
}

/// The task an icon asked to run, from Handyman's arguments.
pub fn task_to_run<S: AsRef<str>>(args: &[S]) -> Option<i64> {
    let at = args.iter().position(|arg| arg.as_ref() == RUN_TASK)?;
    args.get(at + 1)?.as_ref().parse().ok().filter(|id| *id > 0)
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
/// are two buttons, and neither is taken for Handyman's own window.
pub fn taskbar_id(app_id: &str, task_id: i64) -> String {
    format!("{app_id}.task.{task_id}")
}

/// What to do about one icon after the tasks changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IconChange {
    /// Its task was deleted: delete the icon.
    Remove(Icon),
    /// Its task was renamed: make it again under the new name.
    Rename { icon: Icon, name: String },
}

/// What the icons need after the tasks changed, given every task's id and name.
pub fn icon_changes(icons: &[Icon], tasks: &[(i64, String)]) -> Vec<IconChange> {
    icons
        .iter()
        .filter_map(|icon| match tasks.iter().find(|(id, _)| *id == icon.task_id) {
            None => Some(IconChange::Remove(icon.clone())),
            Some((_, name)) if name.trim() != icon.name => Some(IconChange::Rename {
                icon: icon.clone(),
                name: name.trim().to_string(),
            }),
            Some(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

    fn icon(task_id: i64, place: Place, name: &str) -> Icon {
        Icon {
            task_id,
            place,
            path: format!("C:\\Users\\me\\Desktop\\{name}.lnk"),
            name: name.into(),
        }
    }

    #[test]
    fn the_task_comes_from_the_arguments() {
        assert_eq!(task_to_run(&["--run-task", "12"]), Some(12));
        assert_eq!(
            task_to_run(&["C:\\handyman.exe".to_string(), "--run-task".into(), "3".into()]),
            Some(3)
        );
        assert_eq!(task_to_run(&["--autostart"]), None);
        assert_eq!(task_to_run(&["--run-task"]), None);
        assert_eq!(task_to_run(&["--run-task", "twelve"]), None);
        assert_eq!(task_to_run(&["--run-task", "0"]), None);
        assert_eq!(task_to_run(&["--run-task", "-4"]), None);
        assert_eq!(
            task_to_run(&[run_arguments(7)]),
            None,
            "one argument with a space isn't two"
        );
        let arguments = run_arguments(7);
        let split: Vec<&str> = arguments.split(' ').collect();
        assert_eq!(task_to_run(&split), Some(7));
    }

    #[test]
    fn icon_names_are_safe_and_numbered() {
        assert_eq!(icon_file_name("Clear Temp folder", 1), "Clear Temp folder.lnk");
        assert_eq!(icon_file_name("Clear Temp folder", 2), "Clear Temp folder (2).lnk");
        assert_eq!(icon_file_name("Back up: D:\\code?", 1), "Back up D code.lnk");
        assert_eq!(icon_file_name("con", 1), "con task.lnk");
        assert_eq!(
            taskbar_id("com.sanjeevnode.handyman", 4),
            "com.sanjeevnode.handyman.task.4"
        );
    }

    #[test]
    fn deleted_tasks_lose_their_icons_and_renamed_ones_follow() {
        let icons = vec![
            icon(1, Place::Desktop, "Clear Temp folder"),
            icon(1, Place::StartMenu, "Clear Temp folder"),
            icon(2, Place::Desktop, "Shut down"),
            icon(3, Place::Desktop, "Tidy Downloads"),
        ];
        let tasks = vec![
            (1, "Clear Temp folder".to_string()),
            (3, "Tidy my Downloads ".to_string()),
        ];
        assert_eq!(
            icon_changes(&icons, &tasks),
            vec![
                IconChange::Remove(icons[2].clone()),
                IconChange::Rename {
                    icon: icons[3].clone(),
                    name: "Tidy my Downloads".into(),
                },
            ]
        );
    }

    #[test]
    fn the_list_is_kept_and_cleared() {
        let (store, _registry, _dir) = setup();
        let store = store.into_inner().unwrap();
        assert!(icons(&store).unwrap().is_empty());
        let list = vec![icon(1, Place::Desktop, "A"), icon(1, Place::StartMenu, "A")];
        set_icons(&store, &list).unwrap();
        assert_eq!(icons(&store).unwrap(), list);
        set_icons(&store, &[]).unwrap();
        assert_eq!(store.setting(ICONS).unwrap(), None);
        store.set_setting(ICONS, "not json").unwrap();
        assert!(icons(&store).unwrap().is_empty());
    }
}
