//! Old files in one folder, such as Gradle's build cache entries or Cargo's downloaded
//! crates. The preview shows each folder as one item, "1,204 entries older than 30 days",
//! rather than thousands of lines; the run deletes the same files and nothing newer.

use std::fs;
use std::path::Path;
use std::time::SystemTime;

use handyman_module::{Change, ItemOutcome, PlanItem, StepPlan, WorkContext};
use handyman_ops::delete_forever;
use jiff::{SignedDuration, Timestamp};

use crate::skipped;

/// Which files in a folder count.
pub(crate) type Wanted = fn(&str) -> bool;

/// Adds one item for the files directly in `folder` that `wanted` picks and that haven't
/// changed for `days`. The item's `modified` is the newest of them: the run deletes the
/// files no newer than that, so one used since the preview stays.
pub(crate) fn plan_old_files(
    folder: &Path,
    group: &str,
    wanted: Wanted,
    days: u32,
    what: (&str, &str),
    cx: &WorkContext<'_>,
    plan: &mut StepPlan,
) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let cutoff = cutoff(cx.now, days);
    let (mut count, mut bytes, mut newest) = (0usize, 0u64, None::<SystemTime>);
    for entry in entries.flatten() {
        if cx.stop.is_stopped() {
            return;
        }
        if !entry.file_name().to_str().is_some_and(wanted) {
            continue;
        }
        // Not followed: a link is never one of these files.
        let Ok(meta) = entry.metadata() else { continue };
        let Ok(modified) = meta.modified() else { continue };
        if !meta.is_file() || modified > cutoff {
            continue;
        }
        count += 1;
        bytes += meta.len();
        newest = newest.max(Some(modified));
    }
    if count == 0 {
        return;
    }
    if let Err(why) = cx.never_touch.check(folder) {
        plan.skipped.push(skipped(folder, why));
        return;
    }
    let (one, many) = what;
    let mut item = PlanItem::path(Change::DeleteForever, folder, group, bytes);
    item.modified = newest.and_then(|when| Timestamp::try_from(when).ok());
    item.detail = Some(match count {
        1 => format!("1 {one} older than {days} days"),
        n => format!("{n} {many} older than {days} days"),
    });
    plan.items.push(item);
}

/// Deletes what [`plan_old_files`] planned: the files `wanted` picks that are no newer
/// than the item's `modified`.
pub(crate) fn clear_old_files(
    folder: &Path,
    item: &PlanItem,
    wanted: Wanted,
    cx: &WorkContext<'_>,
) -> Vec<ItemOutcome> {
    let Some(upto) = item.modified.and_then(|when| SystemTime::try_from(when).ok()) else {
        return vec![ItemOutcome::Skipped("Nothing to do.".into())];
    };
    let Ok(entries) = fs::read_dir(folder) else {
        return vec![ItemOutcome::Skipped("It was already gone.".into())];
    };
    let (mut freed, mut left, mut why) = (0u64, 0usize, None::<String>);
    for entry in entries.flatten() {
        if cx.stop.is_stopped() {
            why.get_or_insert_with(|| "Stopped before it was finished.".into());
            break;
        }
        if !entry.file_name().to_str().is_some_and(wanted) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() || meta.modified().map_or(true, |modified| modified > upto) {
            continue;
        }
        let removal = delete_forever(&entry.path(), Some(upto), &|| cx.stop.is_stopped());
        freed += removal.freed;
        if !removal.complete() && !removal.already_gone {
            left += 1;
            if let Some(reason) = removal.why_left {
                why.get_or_insert(reason);
            }
        }
    }
    let mut outcomes = Vec::new();
    if freed > 0 || left == 0 {
        outcomes.push(ItemOutcome::Done { freed });
    }
    if left > 0 || why.is_some() {
        let why = why.unwrap_or_else(|| "A program has them open.".into());
        outcomes.push(ItemOutcome::Skipped(match left {
            0 | 1 => why,
            n => format!("{n} files were left. {why}"),
        }));
    }
    outcomes
}

pub(crate) fn cutoff(now: Timestamp, days: u32) -> SystemTime {
    let when = now
        .checked_sub(SignedDuration::from_hours(i64::from(days) * 24))
        .unwrap_or(Timestamp::MIN);
    SystemTime::try_from(when).unwrap_or(SystemTime::UNIX_EPOCH)
}
