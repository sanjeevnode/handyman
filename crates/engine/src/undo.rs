//! Undo from the activity log: a moved file goes back where it was, and something sent
//! to the Recycle Bin comes back out. Each can be undone once, for 30 days.

use std::path::Path;
use std::sync::Mutex;

use handyman_ops::{BinItem, RecycleBin, move_error, move_file};
use handyman_safety::same_path;
use handyman_store::{ActivityRow, Store, Timestamp, UNDO_DAYS};
use jiff::SignedDuration;
use serde::Serialize;

use crate::{Result, lock};

/// How an undo went.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Undone {
    /// How many came back.
    pub put_back: usize,
    /// What couldn't, each as a sentence that starts with the file's name.
    pub problems: Vec<String>,
}

impl Undone {
    /// One line for a notification or the window, such as "Put back 12 files".
    pub fn sentence(&self) -> String {
        let back = match self.put_back {
            0 => None,
            1 => Some("Put back 1 file".to_string()),
            n => Some(format!("Put back {n} files")),
        };
        match (back, self.problems.as_slice()) {
            (Some(back), []) => back,
            (None, []) => "Nothing to undo".into(),
            (None, [one]) => one.clone(),
            (back, problems) => {
                let left = match problems.len() {
                    1 => problems[0].clone(),
                    n => format!("{n} couldn't be put back. {}", problems[0]),
                };
                match back {
                    Some(back) => format!("{back}. {left}"),
                    None => left,
                }
            }
        }
    }
}

/// Undoes lines of the activity log, in the order given. Lines already undone are passed
/// over; lines that can't be undone say why.
pub fn undo_activity(store: &Mutex<Store>, bin: &dyn RecycleBin, ids: &[i64], now: Timestamp) -> Result<Undone> {
    let mut undone = Undone::default();
    // Read once, and only if something came from the Recycle Bin.
    let mut in_bin: Option<std::result::Result<Vec<BinItem>, String>> = None;
    for &id in ids {
        let Some(row) = lock(store).activity_row(id)? else {
            undone.problems.push("That line of the activity log is gone.".into());
            continue;
        };
        let name = row
            .entry
            .path
            .as_deref()
            .map(|path| file_name(Path::new(path)))
            .unwrap_or_default();
        let Some(state) = row.undo else {
            undone.problems.push(format!("{name} can't be undone."));
            continue;
        };
        if state.undone_at.is_some() {
            continue;
        }
        if !state.ready(now) {
            undone.problems.push(format!(
                "{name} was changed more than {UNDO_DAYS} days ago, so it can't be undone."
            ));
            continue;
        }
        let result = match row.entry.kind.as_str() {
            "moved" => put_back_move(&row),
            "recycled" => {
                let items = in_bin.get_or_insert_with(|| bin.list());
                match items {
                    Ok(items) => restore(&row, bin, items),
                    Err(why) => Err(why.clone()),
                }
            }
            _ => Err("can't be undone.".into()),
        };
        match result {
            Ok(()) => {
                lock(store).mark_undone(id, now)?;
                undone.put_back += 1;
            }
            Err(why) => undone.problems.push(format!("{name}: {why}")),
        }
    }
    Ok(undone)
}

/// Moves a file back from where it was moved to. If its old place is taken now, it gets a
/// number, as any move does.
fn put_back_move(row: &ActivityRow) -> std::result::Result<(), String> {
    let (Some(from), Some(now_at)) = (row.entry.path.as_deref(), row.entry.detail.as_deref()) else {
        return Err("Handyman didn't note where it went.".into());
    };
    let now_at = Path::new(now_at);
    if std::fs::symlink_metadata(now_at).is_err() {
        return Err(format!("it's no longer at {}.", now_at.display()));
    }
    move_file(now_at, Path::new(from))
        .map(|_| ())
        .map_err(|err| lowercase_first(&move_error(&err, now_at)))
}

/// Takes something back out of the Recycle Bin: the item with the same original place that
/// was deleted closest to when the activity log noted it.
fn restore(row: &ActivityRow, bin: &dyn RecycleBin, items: &mut Vec<BinItem>) -> std::result::Result<(), String> {
    let Some(original) = row.entry.path.as_deref().map(Path::new) else {
        return Err("Handyman didn't note where it was.".into());
    };
    // The log is written in batches, so a delete can be a while before its line.
    let earliest = row.at.checked_sub(SignedDuration::from_hours(6)).unwrap_or(row.at);
    let latest = row.at.checked_add(SignedDuration::from_mins(5)).unwrap_or(row.at);
    let found = items
        .iter()
        .enumerate()
        .filter(|(_, item)| same_path(&item.original, original))
        .filter(|(_, item)| item.deleted_at >= earliest && item.deleted_at <= latest)
        .min_by_key(|(_, item)| item.deleted_at.duration_since(row.at).abs())
        .map(|(index, _)| index);
    let Some(index) = found else {
        return Err("it's no longer in the Recycle Bin.".into());
    };
    bin.restore(&items[index]).map_err(|why| lowercase_first(&why))?;
    items.swap_remove(index);
    Ok(())
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// "It was already gone." reads as "it was already gone." after a file name and a colon.
fn lowercase_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if !text.starts_with("Windows") && !text.starts_with("Handyman") => {
            first.to_lowercase().chain(chars).collect()
        }
        _ => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use handyman_ops::FolderBin;
    use handyman_store::ActivityEntry;

    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn moves_go_back_and_the_recycle_bin_gives_things_back() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("Downloads/Documents")).unwrap();
        fs::create_dir_all(root.join("bin")).unwrap();
        let bin = FolderBin::new(root.join("bin"));

        // A file Organising moved, and a screenshot Cleaning sent to the Recycle Bin.
        let (from, to) = (root.join("Downloads/a.pdf"), root.join("Downloads/Documents/a.pdf"));
        fs::write(&to, "pdf").unwrap();
        let shot = root.join("shot.png");
        let when = Timestamp::now();
        bin.add(&shot, when, 3);

        let store = Mutex::new(Store::open_in_memory().unwrap());
        let ids = {
            let store = lock(&store);
            let run = store.start_run(None, "Tidy", "button", when).unwrap();
            let entry = |kind: &str, path: &Path, detail: Option<&Path>| ActivityEntry {
                kind: kind.into(),
                path: Some(path.display().to_string()),
                detail: detail.map(|detail| detail.display().to_string()),
                bytes: Some(3),
            };
            store
                .add_activity(
                    run,
                    when,
                    &[
                        entry("moved", &from, Some(&to)),
                        entry("recycled", &shot, None),
                        entry("deleted", &shot, None),
                    ],
                )
                .unwrap();
            store
                .activity(run)
                .unwrap()
                .iter()
                .map(|row| row.id)
                .collect::<Vec<_>>()
        };

        let undone = undo_activity(&store, &bin, &ids[..2], Timestamp::now()).unwrap();
        assert_eq!(
            undone,
            Undone {
                put_back: 2,
                problems: vec![]
            }
        );
        assert_eq!(undone.sentence(), "Put back 2 files");
        assert_eq!(fs::read_to_string(&from).unwrap(), "pdf");
        assert!(!to.exists());
        assert!(shot.exists());
        assert!(bin.items().is_empty());

        // Each can be undone once; a permanent delete never.
        let again = undo_activity(&store, &bin, &ids, Timestamp::now()).unwrap();
        assert_eq!(again.put_back, 0);
        assert_eq!(again.problems, ["shot.png can't be undone."]);
    }

    #[test]
    fn a_file_moved_again_since_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let bin = FolderBin::new(dir.path());
        let store = Mutex::new(Store::open_in_memory().unwrap());
        let id = {
            let store = lock(&store);
            let run = store
                .start_run(None, "Tidy", "button", at("2026-12-09T10:00:00Z"))
                .unwrap();
            let entry = ActivityEntry {
                kind: "moved".into(),
                path: Some(dir.path().join("a.pdf").display().to_string()),
                detail: Some(dir.path().join("Documents/a.pdf").display().to_string()),
                bytes: Some(3),
            };
            store.add_activity(run, at("2026-12-09T10:00:00Z"), &[entry]).unwrap();
            store.activity(run).unwrap()[0].id
        };
        let undone = undo_activity(&store, &bin, &[id], at("2026-12-10T10:00:00Z")).unwrap();
        assert_eq!(undone.put_back, 0);
        assert!(undone.problems[0].starts_with("a.pdf: it's no longer at"));

        let late = undo_activity(&store, &bin, &[id], at("2027-02-01T00:00:00Z")).unwrap();
        assert_eq!(
            late.problems,
            ["a.pdf was changed more than 30 days ago, so it can't be undone."]
        );
    }
}
