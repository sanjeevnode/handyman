//! SQLite storage: tasks, runs, the activity log, undo records and settings, all in one
//! file in the user's app data folder.
//!
//! The schema is versioned with SQLite's `user_version`. Each entry in [`MIGRATIONS`] moves
//! the database up one version, inside a transaction, so a half-finished upgrade never
//! sticks. Never edit a migration that has shipped: add a new one.

use std::path::Path;
use std::time::Duration;

pub use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, params};

mod runs;
mod tasks;

pub use runs::{ActivityEntry, ActivityRow, Outcome, RunRow, Sizes, UNDO_DAYS, UndoState};
pub use tasks::TaskRow;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("this database was made by a newer version of Handyman (schema {found}, this build knows up to {known})")]
    TooNew { found: i64, known: i64 },
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Schema changes, oldest first. Index 0 takes an empty database to version 1.
pub const MIGRATIONS: &[&str] = &[
    // Version 1: the first schema.
    r#"
    CREATE TABLE tasks (
        id          INTEGER PRIMARY KEY,
        name        TEXT    NOT NULL,
        enabled     INTEGER NOT NULL DEFAULT 1,
        recipe      TEXT    NOT NULL,
        created_at  TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
        updated_at  TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
    );

    CREATE TABLE runs (
        id           INTEGER PRIMARY KEY,
        task_id      INTEGER REFERENCES tasks(id) ON DELETE SET NULL,
        started_by   TEXT    NOT NULL,
        started_at   TEXT    NOT NULL,
        finished_at  TEXT,
        outcome      TEXT    CHECK (outcome IN ('done', 'skipped', 'failed', 'stopped')),
        freed_bytes  INTEGER NOT NULL DEFAULT 0,
        summary      TEXT
    );
    CREATE INDEX runs_by_time ON runs(started_at);

    CREATE TABLE activity (
        id      INTEGER PRIMARY KEY,
        run_id  INTEGER NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
        at      TEXT    NOT NULL,
        kind    TEXT    NOT NULL,
        path    TEXT,
        detail  TEXT,
        bytes   INTEGER
    );
    CREATE INDEX activity_by_run ON activity(run_id);

    CREATE TABLE undo (
        id           INTEGER PRIMARY KEY,
        activity_id  INTEGER NOT NULL REFERENCES activity(id) ON DELETE CASCADE,
        kind         TEXT    NOT NULL,
        from_path    TEXT    NOT NULL,
        to_path      TEXT,
        expires_at   TEXT    NOT NULL,
        undone_at    TEXT
    );

    CREATE TABLE settings (
        key    TEXT PRIMARY KEY,
        value  TEXT NOT NULL
    );
    "#,
    // Version 2: the task engine. When the user last approved a task's preview, when the
    // scheduler last looked at it, and the task's name on each run, so the activity log
    // still reads well after a task is deleted.
    r#"
    ALTER TABLE tasks ADD COLUMN preview_approved_at TEXT;
    ALTER TABLE tasks ADD COLUMN last_checked_at TEXT;
    ALTER TABLE runs ADD COLUMN task_name TEXT;
    CREATE INDEX runs_by_task ON runs(task_id, started_at);
    "#,
    // Version 3: cleaning. How much a run deleted, recycled or moved, freed or not. Sending
    // to the Recycle Bin frees nothing, but the big-change check still compares sizes.
    r#"
    ALTER TABLE runs ADD COLUMN changed_bytes INTEGER NOT NULL DEFAULT 0;
    "#,
];

/// The schema version this build creates and expects.
pub fn latest_version() -> i64 {
    MIGRATIONS.len() as i64
}

/// An open Handyman database.
pub struct Store {
    conn: Connection,
}

/// Times are stored as UTC text to the second, such as `2026-12-09T09:00:00Z`. One fixed
/// format keeps them in order when SQLite compares them as text.
pub(crate) fn stamp(at: Timestamp) -> String {
    at.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub(crate) fn read_time(column: usize, text: &str) -> rusqlite::Result<Timestamp> {
    text.parse().map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, Box::new(error))
    })
}

pub(crate) fn read_optional_time(column: usize, text: Option<String>) -> rusqlite::Result<Option<Timestamp>> {
    text.map(|text| read_time(column, &text)).transpose()
}

/// Byte counts are `u64` in Rust and `INTEGER` (signed 64-bit) in SQLite.
pub(crate) fn to_db(bytes: u64) -> i64 {
    i64::try_from(bytes).unwrap_or(i64::MAX)
}

pub(crate) fn from_db(bytes: i64) -> u64 {
    u64::try_from(bytes).unwrap_or(0)
}

impl Store {
    /// Opens (or creates) the database file and brings its schema up to date.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::prepare(conn)
    }

    /// An empty database in memory, for tests.
    pub fn open_in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(conn: Connection) -> Result<Self> {
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "foreign_keys", true)?;
        let mut store = Store { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&mut self) -> Result<()> {
        let found = self.schema_version()?;
        let known = latest_version();
        if found > known {
            return Err(StoreError::TooNew { found, known });
        }
        for (index, sql) in MIGRATIONS.iter().enumerate().skip(found as usize) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", index as i64 + 1)?;
            tx.commit()?;
        }
        Ok(())
    }

    /// The schema version the database is at.
    pub fn schema_version(&self) -> Result<i64> {
        Ok(self.conn.query_row("PRAGMA user_version", [], |row| row.get(0))?)
    }

    /// Reads one setting.
    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    /// Saves one setting, replacing any earlier value.
    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Every setting, by key.
    pub fn settings(&self) -> Result<Vec<(String, String)>> {
        let mut query = self.conn.prepare("SELECT key, value FROM settings ORDER BY key")?;
        let rows = query
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Forgets one setting, so it goes back to its usual value.
    pub fn remove_setting(&self, key: &str) -> Result<()> {
        self.conn.execute("DELETE FROM settings WHERE key = ?1", params![key])?;
        Ok(())
    }

    /// Runs `work` as one change: if it returns an error, everything it changed in the
    /// database is undone. Calls inside `work` use this store as usual.
    pub fn in_one_go<T, E: From<StoreError>>(
        &self,
        work: impl FnOnce() -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        let change = self.conn.unchecked_transaction().map_err(StoreError::from)?;
        let done = work()?;
        change.commit().map_err(StoreError::from)?;
        Ok(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_database_is_at_the_latest_version() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.schema_version().unwrap(), latest_version());
        assert_eq!(store.task_count().unwrap(), 0);
    }

    #[test]
    fn settings_round_trip_and_replace() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.setting("theme").unwrap(), None);
        store.set_setting("autostart_asked", "yes").unwrap();
        store.set_setting("autostart_asked", "no").unwrap();
        assert_eq!(store.setting("autostart_asked").unwrap().as_deref(), Some("no"));
    }

    #[test]
    fn settings_are_listed_and_removed() {
        let store = Store::open_in_memory().unwrap();
        store.set_setting("b", "2").unwrap();
        store.set_setting("a", "1").unwrap();
        assert_eq!(
            store.settings().unwrap(),
            [("a".to_string(), "1".to_string()), ("b".to_string(), "2".to_string())]
        );
        store.remove_setting("a").unwrap();
        assert_eq!(store.setting("a").unwrap(), None);
    }

    #[test]
    fn a_change_in_one_go_is_undone_when_it_fails() {
        let store = Store::open_in_memory().unwrap();
        store.set_setting("kept", "before").unwrap();
        let failed: std::result::Result<(), StoreError> = store.in_one_go(|| {
            store.set_setting("kept", "during")?;
            store.set_setting("new", "1")?;
            Err(StoreError::TooNew { found: 0, known: 0 })
        });
        assert!(failed.is_err());
        assert_eq!(store.setting("kept").unwrap().as_deref(), Some("before"));
        assert_eq!(store.setting("new").unwrap(), None);

        store
            .in_one_go(|| -> Result<()> { store.set_setting("kept", "after") })
            .unwrap();
        assert_eq!(store.setting("kept").unwrap().as_deref(), Some("after"));
    }

    #[test]
    fn reopening_a_file_keeps_data_and_does_not_migrate_twice() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("handyman.db");
        {
            let store = Store::open(&path).unwrap();
            store.set_setting("kept", "1").unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), latest_version());
        assert_eq!(store.setting("kept").unwrap().as_deref(), Some("1"));
    }

    #[test]
    fn a_version_1_database_upgrades_and_keeps_its_tasks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("handyman.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(MIGRATIONS[0]).unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            conn.execute("INSERT INTO tasks (name, recipe) VALUES ('Kept', '{}')", [])
                .unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), latest_version());
        let tasks = store.tasks().unwrap();
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].name, "Kept");
        assert_eq!(tasks[0].preview_approved_at, None);
    }

    #[test]
    fn refuses_a_database_from_a_newer_build() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("handyman.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "user_version", latest_version() + 1).unwrap();
        }
        assert!(matches!(Store::open(&path), Err(StoreError::TooNew { .. })));
    }

    #[test]
    fn deleting_a_run_removes_its_activity() {
        let store = Store::open_in_memory().unwrap();
        store
            .conn
            .execute_batch(
                "INSERT INTO runs (id, started_by, started_at) VALUES (1, 'button', '2026-12-09T09:00:00Z');
                 INSERT INTO activity (run_id, at, kind) VALUES (1, '2026-12-09T09:00:01Z', 'deleted');
                 DELETE FROM runs WHERE id = 1;",
            )
            .unwrap();
        let left: i64 = store
            .conn
            .query_row("SELECT COUNT(*) FROM activity", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }
}
