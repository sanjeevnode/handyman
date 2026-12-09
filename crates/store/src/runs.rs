//! Runs and the activity log: every time a task ran, how it ended, and what it changed.

use std::path::PathBuf;

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::{Result, Store, Timestamp, from_db, read_optional_time, read_time, stamp, to_db};

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    /// It did what it set out to do. Some items may still have been skipped.
    Done,
    /// It did nothing: a condition was not met, or it is waiting for a preview.
    Skipped,
    /// It could not finish.
    Failed,
    /// The user pressed Stop, or Handyman closed part way through.
    Stopped,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Done => "done",
            Outcome::Skipped => "skipped",
            Outcome::Failed => "failed",
            Outcome::Stopped => "stopped",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "done" => Outcome::Done,
            "skipped" => Outcome::Skipped,
            "failed" => Outcome::Failed,
            "stopped" => Outcome::Stopped,
            _ => return None,
        })
    }
}

/// One run of a task.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunRow {
    pub id: i64,
    /// None once the task is deleted.
    pub task_id: Option<i64>,
    /// The task's name when it ran.
    pub task_name: Option<String>,
    /// What started it: `button`, `startup`, `schedule`, and later `newFile` or `shortcut`.
    pub started_by: String,
    pub started_at: Timestamp,
    /// None while it is still running.
    pub finished_at: Option<Timestamp>,
    pub outcome: Option<Outcome>,
    pub freed_bytes: u64,
    /// The size of everything it deleted, recycled or moved. Sending to the Recycle Bin
    /// frees nothing, so this can be more than `freed_bytes`.
    pub changed_bytes: u64,
    /// One line for the activity list, such as "Deleted 412 files".
    pub summary: Option<String>,
}

/// How much a run freed and changed. See [`RunRow`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sizes {
    pub freed: u64,
    pub changed: u64,
}

impl Sizes {
    /// A run that deleted for good: what it changed it freed.
    pub fn freed(bytes: u64) -> Self {
        Sizes {
            freed: bytes,
            changed: bytes,
        }
    }
}

/// One line of the activity log: a file deleted or moved, an item skipped and why, an
/// app closed. `kind` is a short word the window turns into an icon and a verb.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEntry {
    pub kind: String,
    pub path: Option<String>,
    pub detail: Option<String>,
    pub bytes: Option<u64>,
}

/// An activity entry as saved.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityRow {
    pub id: i64,
    pub run_id: i64,
    pub at: Timestamp,
    #[serde(flatten)]
    pub entry: ActivityEntry,
    /// For a move or a Recycle Bin delete: until when it can be undone, and when it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undo: Option<UndoState>,
}

/// Whether a line of the activity log can still be undone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoState {
    pub expires_at: Timestamp,
    pub undone_at: Option<Timestamp>,
}

impl UndoState {
    /// It can be undone now.
    pub fn ready(&self, now: Timestamp) -> bool {
        self.undone_at.is_none() && now < self.expires_at
    }
}

/// How long a move or a Recycle Bin delete can be undone from the activity log. The same
/// as Empty Recycle Bin's default, so what can be undone is still there.
pub const UNDO_DAYS: i64 = 30;

/// The activity kinds that can be undone, and how.
fn undo_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "moved" => Some("move"),
        "recycled" => Some("restore"),
        _ => None,
    }
}

const ACTIVITY_COLUMNS: &str = "a.id, a.run_id, a.at, a.kind, a.path, a.detail, a.bytes, u.expires_at, u.undone_at";
const ACTIVITY_FROM: &str = "activity a LEFT JOIN undo u ON u.activity_id = a.id";

const RUN_COLUMNS: &str =
    "id, task_id, task_name, started_by, started_at, finished_at, outcome, freed_bytes, summary, changed_bytes";

fn read_run(row: &Row<'_>) -> rusqlite::Result<RunRow> {
    let outcome: Option<String> = row.get(6)?;
    Ok(RunRow {
        id: row.get(0)?,
        task_id: row.get(1)?,
        task_name: row.get(2)?,
        started_by: row.get(3)?,
        started_at: read_time(4, &row.get::<_, String>(4)?)?,
        finished_at: read_optional_time(5, row.get(5)?)?,
        outcome: outcome.as_deref().and_then(Outcome::parse),
        freed_bytes: from_db(row.get(7)?),
        changed_bytes: from_db(row.get(9)?),
        summary: row.get(8)?,
    })
}

fn read_activity(row: &Row<'_>) -> rusqlite::Result<ActivityRow> {
    let bytes: Option<i64> = row.get(6)?;
    Ok(ActivityRow {
        id: row.get(0)?,
        run_id: row.get(1)?,
        at: read_time(2, &row.get::<_, String>(2)?)?,
        entry: ActivityEntry {
            kind: row.get(3)?,
            path: row.get(4)?,
            detail: row.get(5)?,
            bytes: bytes.map(from_db),
        },
        undo: match row.get::<_, Option<String>>(7)? {
            Some(expires_at) => Some(UndoState {
                expires_at: read_time(7, &expires_at)?,
                undone_at: read_optional_time(8, row.get(8)?)?,
            }),
            None => None,
        },
    })
}

impl Store {
    /// Records that a task started running, and returns the run's id.
    pub fn start_run(&self, task_id: Option<i64>, task_name: &str, started_by: &str, at: Timestamp) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO runs (task_id, task_name, started_by, started_at) VALUES (?1, ?2, ?3, ?4)",
            params![task_id, task_name, started_by, stamp(at)],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Records how a run ended.
    pub fn finish_run(&self, run_id: i64, outcome: Outcome, at: Timestamp, sizes: Sizes, summary: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE runs SET outcome = ?2, finished_at = ?3, freed_bytes = ?4, changed_bytes = ?5, summary = ?6
             WHERE id = ?1",
            params![
                run_id,
                outcome.as_str(),
                stamp(at),
                to_db(sizes.freed),
                to_db(sizes.changed),
                summary
            ],
        )?;
        Ok(())
    }

    /// How much the task's last run that changed anything deleted, recycled or moved.
    /// The big-change check compares the next run with it.
    pub fn last_changed_bytes(&self, task_id: i64) -> Result<Option<u64>> {
        let bytes: Option<i64> = self
            .conn
            .query_row(
                "SELECT changed_bytes FROM runs
                 WHERE task_id = ?1 AND outcome = 'done' AND changed_bytes > 0
                 ORDER BY id DESC LIMIT 1",
                params![task_id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(bytes.map(from_db))
    }

    /// Forgets finished runs that started before `before`, with their activity lines and
    /// undo records. Returns how many runs went.
    pub fn forget_runs_before(&self, before: Timestamp) -> Result<usize> {
        Ok(self.conn.execute(
            "DELETE FROM runs WHERE started_at < ?1 AND finished_at IS NOT NULL",
            params![stamp(before)],
        )?)
    }

    /// Marks runs that never finished, because Handyman closed or crashed part way
    /// through, as stopped. Call once at startup. Returns how many there were.
    pub fn close_unfinished_runs(&self, at: Timestamp) -> Result<usize> {
        Ok(self.conn.execute(
            "UPDATE runs SET outcome = 'stopped', finished_at = ?1,
                 summary = 'Handyman closed before this finished'
             WHERE finished_at IS NULL",
            params![stamp(at)],
        )?)
    }

    /// Adds lines to a run's activity log, all in one transaction, so a run that deletes
    /// thousands of files writes them quickly.
    pub fn add_activity(&self, run_id: i64, at: Timestamp, entries: &[ActivityEntry]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        {
            let mut insert = tx.prepare_cached(
                "INSERT INTO activity (run_id, at, kind, path, detail, bytes) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            let mut undo = tx.prepare_cached(
                "INSERT INTO undo (activity_id, kind, from_path, to_path, expires_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            let expires_at = stamp(
                at.checked_add(jiff::SignedDuration::from_hours(UNDO_DAYS * 24))
                    .unwrap_or(at),
            );
            let at = stamp(at);
            for entry in entries {
                insert.execute(params![
                    run_id,
                    at,
                    entry.kind,
                    entry.path,
                    entry.detail,
                    entry.bytes.map(to_db)
                ])?;
                if let (Some(kind), Some(path)) = (undo_kind(&entry.kind), &entry.path) {
                    let to = if kind == "move" { entry.detail.as_deref() } else { None };
                    undo.execute(params![tx.last_insert_rowid(), kind, path, to, expires_at])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// One run, if it exists.
    pub fn run(&self, id: i64) -> Result<Option<RunRow>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {RUN_COLUMNS} FROM runs WHERE id = ?1"),
                params![id],
                read_run,
            )
            .optional()?)
    }

    /// Runs, newest first. Pass the oldest id you have as `before` to read further back.
    pub fn runs(&self, limit: u32, before: Option<i64>) -> Result<Vec<RunRow>> {
        let mut query = self.conn.prepare(&format!(
            "SELECT {RUN_COLUMNS} FROM runs WHERE ?1 IS NULL OR id < ?1 ORDER BY id DESC LIMIT ?2"
        ))?;
        let rows = query
            .query_map(params![before, limit], read_run)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// A task's most recent run.
    pub fn last_run(&self, task_id: i64) -> Result<Option<RunRow>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {RUN_COLUMNS} FROM runs WHERE task_id = ?1 ORDER BY id DESC LIMIT 1"),
                params![task_id],
                read_run,
            )
            .optional()?)
    }

    /// A run's activity log, in the order it happened.
    pub fn activity(&self, run_id: i64) -> Result<Vec<ActivityRow>> {
        let mut query = self.conn.prepare(&format!(
            "SELECT {ACTIVITY_COLUMNS} FROM {ACTIVITY_FROM} WHERE a.run_id = ?1 ORDER BY a.id"
        ))?;
        let rows = query
            .query_map(params![run_id], read_activity)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// One line of the activity log, if it exists.
    pub fn activity_row(&self, id: i64) -> Result<Option<ActivityRow>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {ACTIVITY_COLUMNS} FROM {ACTIVITY_FROM} WHERE a.id = ?1"),
                params![id],
                read_activity,
            )
            .optional()?)
    }

    /// The places the user put things back with Undo. Tasks leave them alone after that:
    /// the user has said where those things belong.
    pub fn put_back_paths(&self) -> Result<Vec<PathBuf>> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT DISTINCT from_path FROM undo WHERE undone_at IS NOT NULL ORDER BY from_path")?;
        let paths = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .map(|path| path.map(PathBuf::from))
            .collect::<std::result::Result<_, _>>()?;
        Ok(paths)
    }

    /// Records that a line of the activity log was undone.
    pub fn mark_undone(&self, activity_id: i64, at: Timestamp) -> Result<()> {
        self.conn.execute(
            "UPDATE undo SET undone_at = ?2 WHERE activity_id = ?1 AND undone_at IS NULL",
            params![activity_id, stamp(at)],
        )?;
        Ok(())
    }

    /// Space freed by runs that started at or after `since`.
    pub fn freed_since(&self, since: Timestamp) -> Result<u64> {
        let total: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(freed_bytes), 0) FROM runs WHERE started_at >= ?1",
            params![stamp(since)],
            |row| row.get(0),
        )?;
        Ok(from_db(total))
    }

    /// Space freed by runs that started at or after `from` and before `to`.
    pub fn freed_between(&self, from: Timestamp, to: Timestamp) -> Result<u64> {
        let total: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(freed_bytes), 0) FROM runs WHERE started_at >= ?1 AND started_at < ?2",
            params![stamp(from), stamp(to)],
            |row| row.get(0),
        )?;
        Ok(from_db(total))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn deleted(path: &str, bytes: u64) -> ActivityEntry {
        ActivityEntry {
            kind: "deleted".into(),
            path: Some(path.into()),
            detail: None,
            bytes: Some(bytes),
        }
    }

    #[test]
    fn a_run_from_start_to_finish() {
        let store = Store::open_in_memory().unwrap();
        let task = store
            .add_task("Clear Temp", true, "{}", at("2026-12-09T09:00:00Z"))
            .unwrap();
        let run = store
            .start_run(Some(task), "Clear Temp", "button", at("2026-12-09T10:00:00Z"))
            .unwrap();

        let running = store.run(run).unwrap().unwrap();
        assert_eq!((running.outcome, running.finished_at), (None, None));

        store
            .add_activity(
                run,
                at("2026-12-09T10:00:01Z"),
                &[deleted("C:\\a.tmp", 100), deleted("C:\\b.tmp", 50)],
            )
            .unwrap();
        store
            .finish_run(
                run,
                Outcome::Done,
                at("2026-12-09T10:00:02Z"),
                Sizes::freed(150),
                "Deleted 2 files",
            )
            .unwrap();

        let done = store.run(run).unwrap().unwrap();
        assert_eq!(done.outcome, Some(Outcome::Done));
        assert_eq!(done.freed_bytes, 150);
        assert_eq!(done.summary.as_deref(), Some("Deleted 2 files"));
        assert_eq!(store.last_run(task).unwrap().unwrap().id, run);

        let log = store.activity(run).unwrap();
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].entry, deleted("C:\\a.tmp", 100));
    }

    #[test]
    fn moves_and_recycle_bin_deletes_can_be_undone_for_30_days() {
        let store = Store::open_in_memory().unwrap();
        let run = store
            .start_run(None, "Organise", "newFile", at("2026-12-09T10:00:00Z"))
            .unwrap();
        let moved = ActivityEntry {
            kind: "moved".into(),
            path: Some("C:\\Downloads\\a.pdf".into()),
            detail: Some("C:\\Downloads\\Documents\\a.pdf".into()),
            bytes: Some(10),
        };
        let recycled = ActivityEntry {
            kind: "recycled".into(),
            ..deleted("C:\\shot.png", 5)
        };
        store
            .add_activity(
                run,
                at("2026-12-09T10:00:01Z"),
                &[moved, recycled, deleted("C:\\a.tmp", 1)],
            )
            .unwrap();

        let log = store.activity(run).unwrap();
        let undo = log[0].undo.unwrap();
        assert_eq!(undo.expires_at, at("2027-01-08T10:00:01Z"));
        assert!(undo.ready(at("2026-12-20T00:00:00Z")));
        assert!(!undo.ready(at("2027-01-09T00:00:00Z")));
        assert!(log[1].undo.is_some());
        assert_eq!(log[2].undo, None, "a permanent delete can't be undone");

        assert!(store.put_back_paths().unwrap().is_empty());
        store.mark_undone(log[0].id, at("2026-12-10T08:00:00Z")).unwrap();
        assert_eq!(store.put_back_paths().unwrap().len(), 1);
        let row = store.activity_row(log[0].id).unwrap().unwrap();
        assert_eq!(row.undo.unwrap().undone_at, Some(at("2026-12-10T08:00:00Z")));
        assert!(!row.undo.unwrap().ready(at("2026-12-11T00:00:00Z")));
    }

    #[test]
    fn runs_keep_the_task_name_after_the_task_is_deleted() {
        let store = Store::open_in_memory().unwrap();
        let task = store
            .add_task("Old task", true, "{}", at("2026-12-09T09:00:00Z"))
            .unwrap();
        let run = store
            .start_run(Some(task), "Old task", "schedule", at("2026-12-09T10:00:00Z"))
            .unwrap();
        store.delete_task(task).unwrap();
        let row = store.run(run).unwrap().unwrap();
        assert_eq!(row.task_id, None);
        assert_eq!(row.task_name.as_deref(), Some("Old task"));
    }

    #[test]
    fn newest_first_with_paging() {
        let store = Store::open_in_memory().unwrap();
        let ids: Vec<_> = (0..5)
            .map(|n| {
                store
                    .start_run(None, "t", "button", at(&format!("2026-12-0{}T10:00:00Z", n + 1)))
                    .unwrap()
            })
            .collect();
        let first: Vec<_> = store.runs(2, None).unwrap().into_iter().map(|r| r.id).collect();
        assert_eq!(first, [ids[4], ids[3]]);
        let next: Vec<_> = store.runs(2, Some(ids[3])).unwrap().into_iter().map(|r| r.id).collect();
        assert_eq!(next, [ids[2], ids[1]]);
    }

    #[test]
    fn freed_space_since_a_time() {
        let store = Store::open_in_memory().unwrap();
        for (day, bytes) in [(1, 1000), (5, 200), (8, 30)] {
            let run = store
                .start_run(None, "t", "schedule", at(&format!("2026-12-0{day}T10:00:00Z")))
                .unwrap();
            store
                .finish_run(
                    run,
                    Outcome::Done,
                    at(&format!("2026-12-0{day}T10:01:00Z")),
                    Sizes::freed(bytes),
                    "",
                )
                .unwrap();
        }
        assert_eq!(store.freed_since(at("2026-12-05T00:00:00Z")).unwrap(), 230);
        assert_eq!(store.freed_since(at("2026-12-09T00:00:00Z")).unwrap(), 0);
        assert_eq!(
            store
                .freed_between(at("2026-12-01T00:00:00Z"), at("2026-12-08T00:00:00Z"))
                .unwrap(),
            1200
        );
        assert_eq!(
            store
                .freed_between(at("2026-12-05T10:00:00Z"), at("2026-12-05T10:00:01Z"))
                .unwrap(),
            200
        );
    }

    #[test]
    fn the_last_run_that_changed_anything_is_the_baseline() {
        let store = Store::open_in_memory().unwrap();
        let task = store
            .add_task("Clear screenshots", true, "{}", at("2026-12-01T09:00:00Z"))
            .unwrap();
        assert_eq!(store.last_changed_bytes(task).unwrap(), None);
        let runs = [
            (Outcome::Done, Sizes { freed: 0, changed: 500 }),
            (Outcome::Done, Sizes::default()),
            (Outcome::Failed, Sizes::freed(9000)),
        ];
        for (day, (outcome, sizes)) in runs.into_iter().enumerate() {
            let when = at(&format!("2026-12-0{}T10:00:00Z", day + 2));
            let run = store.start_run(Some(task), "t", "schedule", when).unwrap();
            store.finish_run(run, outcome, when, sizes, "").unwrap();
        }
        assert_eq!(store.last_changed_bytes(task).unwrap(), Some(500));
        assert_eq!(store.runs(1, None).unwrap()[0].changed_bytes, 9000);
    }

    #[test]
    fn unfinished_runs_are_closed_at_startup() {
        let store = Store::open_in_memory().unwrap();
        let run = store
            .start_run(None, "t", "button", at("2026-12-09T10:00:00Z"))
            .unwrap();
        assert_eq!(store.close_unfinished_runs(at("2026-12-09T11:00:00Z")).unwrap(), 1);
        let row = store.run(run).unwrap().unwrap();
        assert_eq!(row.outcome, Some(Outcome::Stopped));
        assert_eq!(store.close_unfinished_runs(at("2026-12-09T12:00:00Z")).unwrap(), 0);
    }
}
