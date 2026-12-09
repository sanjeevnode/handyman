//! Saved tasks. The recipe JSON is the source of truth; `name` and `enabled` are copies
//! kept beside it so the task list can be read without parsing every recipe.

use rusqlite::{OptionalExtension, Row, params};
use serde::Serialize;

use crate::{Result, Store, Timestamp, read_optional_time, read_time, stamp};

/// A saved task.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRow {
    pub id: i64,
    pub name: String,
    pub enabled: bool,
    /// The recipe, as JSON.
    pub recipe: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    /// When the user last looked at this task's preview and said yes. Cleared when the
    /// task's steps change.
    pub preview_approved_at: Option<Timestamp>,
    /// When the scheduler last checked whether this task was due.
    pub last_checked_at: Option<Timestamp>,
}

const COLUMNS: &str = "id, name, enabled, recipe, created_at, updated_at, preview_approved_at, last_checked_at";

fn read(row: &Row<'_>) -> rusqlite::Result<TaskRow> {
    Ok(TaskRow {
        id: row.get(0)?,
        name: row.get(1)?,
        enabled: row.get(2)?,
        recipe: row.get(3)?,
        created_at: read_time(4, &row.get::<_, String>(4)?)?,
        updated_at: read_time(5, &row.get::<_, String>(5)?)?,
        preview_approved_at: read_optional_time(6, row.get(6)?)?,
        last_checked_at: read_optional_time(7, row.get(7)?)?,
    })
}

impl Store {
    /// Saves a new task and returns its id.
    pub fn add_task(&self, name: &str, enabled: bool, recipe: &str, now: Timestamp) -> Result<i64> {
        let now = stamp(now);
        self.conn.execute(
            "INSERT INTO tasks (name, enabled, recipe, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
            params![name, enabled, recipe, now],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Replaces a task's recipe. Returns false if there is no such task.
    pub fn update_task(&self, id: i64, name: &str, enabled: bool, recipe: &str, now: Timestamp) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE tasks SET name = ?2, enabled = ?3, recipe = ?4, updated_at = ?5 WHERE id = ?1",
            params![id, name, enabled, recipe, stamp(now)],
        )?;
        Ok(changed == 1)
    }

    /// Deletes a task. Its runs stay in the activity log, under the name it had.
    pub fn delete_task(&self, id: i64) -> Result<bool> {
        Ok(self.conn.execute("DELETE FROM tasks WHERE id = ?1", params![id])? == 1)
    }

    /// One task, if it exists.
    pub fn task(&self, id: i64) -> Result<Option<TaskRow>> {
        Ok(self
            .conn
            .query_row(&format!("SELECT {COLUMNS} FROM tasks WHERE id = ?1"), params![id], read)
            .optional()?)
    }

    /// Every task, by name.
    pub fn tasks(&self) -> Result<Vec<TaskRow>> {
        let mut query = self
            .conn
            .prepare(&format!("SELECT {COLUMNS} FROM tasks ORDER BY name COLLATE NOCASE, id"))?;
        let rows = query.query_map([], read)?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Records that the user looked at the task's preview and said yes.
    pub fn approve_preview(&self, id: i64, at: Timestamp) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE tasks SET preview_approved_at = ?2 WHERE id = ?1",
            params![id, stamp(at)],
        )?;
        Ok(changed == 1)
    }

    /// Forgets the approval, so the next run shows the preview again.
    pub fn clear_preview_approval(&self, id: i64) -> Result<()> {
        self.conn
            .execute("UPDATE tasks SET preview_approved_at = NULL WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Records when the scheduler last checked the task.
    pub fn set_last_checked(&self, id: i64, at: Timestamp) -> Result<()> {
        self.conn.execute(
            "UPDATE tasks SET last_checked_at = ?2 WHERE id = ?1",
            params![id, stamp(at)],
        )?;
        Ok(())
    }

    /// How many tasks are saved.
    pub fn task_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM tasks", [], |row| row.get(0))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn add_read_update_and_delete() {
        let store = Store::open_in_memory().unwrap();
        let id = store
            .add_task("Weekly clean", true, "{}", at("2026-12-09T09:00:00Z"))
            .unwrap();
        let task = store.task(id).unwrap().unwrap();
        assert_eq!(task.name, "Weekly clean");
        assert!(task.enabled);
        assert_eq!(task.created_at, at("2026-12-09T09:00:00Z"));
        assert_eq!(task.preview_approved_at, None);

        assert!(
            store
                .update_task(id, "Sunday clean", false, "{\"a\":1}", at("2026-12-10T09:00:00Z"))
                .unwrap()
        );
        let task = store.task(id).unwrap().unwrap();
        assert_eq!(
            (task.name.as_str(), task.enabled, task.recipe.as_str()),
            ("Sunday clean", false, "{\"a\":1}")
        );
        assert_eq!(task.created_at, at("2026-12-09T09:00:00Z"));
        assert_eq!(task.updated_at, at("2026-12-10T09:00:00Z"));

        assert!(store.delete_task(id).unwrap());
        assert!(!store.delete_task(id).unwrap());
        assert_eq!(store.task(id).unwrap(), None);
        assert!(
            !store
                .update_task(id, "x", true, "{}", at("2026-12-10T09:00:00Z"))
                .unwrap()
        );
    }

    #[test]
    fn listed_by_name_ignoring_case() {
        let store = Store::open_in_memory().unwrap();
        let now = at("2026-12-09T09:00:00Z");
        for name in ["clean downloads", "Archive", "Backup"] {
            store.add_task(name, true, "{}", now).unwrap();
        }
        let names: Vec<_> = store.tasks().unwrap().into_iter().map(|t| t.name).collect();
        assert_eq!(names, ["Archive", "Backup", "clean downloads"]);
    }

    #[test]
    fn preview_approval_and_last_checked() {
        let store = Store::open_in_memory().unwrap();
        let id = store.add_task("t", true, "{}", at("2026-12-09T09:00:00Z")).unwrap();
        store.approve_preview(id, at("2026-12-09T09:05:00Z")).unwrap();
        store.set_last_checked(id, at("2026-12-09T09:06:00Z")).unwrap();
        let task = store.task(id).unwrap().unwrap();
        assert_eq!(task.preview_approved_at, Some(at("2026-12-09T09:05:00Z")));
        assert_eq!(task.last_checked_at, Some(at("2026-12-09T09:06:00Z")));
        store.clear_preview_approval(id).unwrap();
        assert_eq!(store.task(id).unwrap().unwrap().preview_approved_at, None);
    }

    #[test]
    fn times_are_stored_to_the_second_in_utc() {
        let store = Store::open_in_memory().unwrap();
        let id = store
            .add_task("t", true, "{}", at("2026-12-09T09:00:00.75+05:30"))
            .unwrap();
        let text: String = store
            .conn
            .query_row("SELECT created_at FROM tasks WHERE id = ?1", [id], |r| r.get(0))
            .unwrap();
        assert_eq!(text, "2026-12-09T03:30:00Z");
    }
}
