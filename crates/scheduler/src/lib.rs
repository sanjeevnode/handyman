//! When scheduled tasks are due, including runs missed while the PC was off.
//!
//! All times are local, in the PC's time zone, and daylight saving is handled: a task set
//! for 02:30 on a night when the clocks skip that hour runs at 03:30 instead.
//!
//! The background part calls [`check`] every half minute or so, passing the last time it
//! looked. A task runs at most once per check, however many times it came due, so a PC
//! that was off for a week runs a daily task once, not seven times.

use handyman_tasks::{Repeat, Schedule, Weekday};
use jiff::civil::{Date, Weekday as CivilWeekday};
use jiff::{SignedDuration, ZonedDateTime};

/// A run counts as on time if it is noticed within this long of its scheduled time.
/// Later than that, it was missed (the PC was off or asleep).
pub const GRACE: SignedDuration = SignedDuration::from_mins(5);

/// How far ahead to look for the next run. A monthly task always fits.
const LOOK_AHEAD_DAYS: i32 = 400;

/// The answer to "is this schedule due?".
#[derive(Debug, Clone, PartialEq)]
pub enum Due {
    /// Not yet. `next` is when it will be, if ever.
    NotYet { next: Option<ZonedDateTime> },
    /// It came due just now: run it.
    OnTime { at: ZonedDateTime },
    /// It came due while the PC was off. Run it now if the schedule catches up,
    /// otherwise skip to the next time.
    Missed { at: ZonedDateTime, catch_up: bool },
}

impl Due {
    /// Whether the task should run now.
    pub fn should_run(&self) -> bool {
        matches!(self, Due::OnTime { .. } | Due::Missed { catch_up: true, .. })
    }
}

/// The first scheduled time strictly after `after`, in `after`'s time zone.
pub fn next_after(schedule: &Schedule, after: &ZonedDateTime) -> Option<ZonedDateTime> {
    let (hour, minute) = schedule.clock()?;
    let mut date = after.date();
    for _ in 0..LOOK_AHEAD_DAYS {
        if runs_on(schedule, date) {
            let at = date
                .at(hour, minute, 0, 0)
                .to_zoned_datetime(after.time_zone().clone())
                .ok()?;
            if at > *after {
                return Some(at);
            }
        }
        date = date.tomorrow().ok()?;
    }
    None
}

/// Whether the schedule came due after `since` and up to `now`.
pub fn check(schedule: &Schedule, since: &ZonedDateTime, now: &ZonedDateTime) -> Due {
    let next = next_after(schedule, since);
    let Some(mut latest) = next.clone().filter(|at| at <= now) else {
        return Due::NotYet { next };
    };
    // Find the most recent time it came due; earlier ones are folded into this one run.
    while let Some(later) = next_after(schedule, &latest).filter(|at| at <= now) {
        latest = later;
    }
    if now.duration_since(&latest) <= GRACE {
        Due::OnTime { at: latest }
    } else {
        Due::Missed {
            at: latest,
            catch_up: schedule.catch_up,
        }
    }
}

fn runs_on(schedule: &Schedule, date: Date) -> bool {
    let weekday = date.weekday();
    match schedule.repeat {
        Repeat::Daily => true,
        Repeat::Weekly => schedule.days.iter().any(|day| civil(*day) == weekday),
        Repeat::Monthly => match schedule.days.first() {
            // The first such weekday of the month falls on days 1 to 7.
            Some(day) => civil(*day) == weekday && date.day() <= 7,
            None => date.day() == 1,
        },
    }
}

fn civil(day: Weekday) -> CivilWeekday {
    match day {
        Weekday::Mon => CivilWeekday::Monday,
        Weekday::Tue => CivilWeekday::Tuesday,
        Weekday::Wed => CivilWeekday::Wednesday,
        Weekday::Thu => CivilWeekday::Thursday,
        Weekday::Fri => CivilWeekday::Friday,
        Weekday::Sat => CivilWeekday::Saturday,
        Weekday::Sun => CivilWeekday::Sunday,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> ZonedDateTime {
        // A zone with daylight saving, so the tests cover it.
        format!("{text}[Europe/London]").parse().unwrap()
    }

    fn schedule(repeat: Repeat, days: &[Weekday], time: &str) -> Schedule {
        Schedule {
            repeat,
            days: days.to_vec(),
            time: time.into(),
            catch_up: true,
        }
    }

    #[test]
    fn weekly_on_sunday_evening() {
        let sundays = schedule(Repeat::Weekly, &[Weekday::Sun], "21:00");
        // Wednesday 9 December 2026
        assert_eq!(
            next_after(&sundays, &at("2026-12-09T10:00")),
            Some(at("2026-12-13T21:00"))
        );
        // Exactly at the time counts as "not after", so it moves on a week.
        assert_eq!(
            next_after(&sundays, &at("2026-12-13T21:00")),
            Some(at("2026-12-20T21:00"))
        );
    }

    #[test]
    fn daily_later_today_or_tomorrow() {
        let daily = schedule(Repeat::Daily, &[], "18:00");
        assert_eq!(
            next_after(&daily, &at("2026-12-09T10:00")),
            Some(at("2026-12-09T18:00"))
        );
        assert_eq!(
            next_after(&daily, &at("2026-12-09T19:00")),
            Some(at("2026-12-10T18:00"))
        );
    }

    #[test]
    fn monthly_on_the_first_monday() {
        let first_monday = schedule(Repeat::Monthly, &[Weekday::Mon], "09:00");
        assert_eq!(
            next_after(&first_monday, &at("2026-12-09T10:00")),
            Some(at("2027-01-04T09:00"))
        );
        let first_of_month = schedule(Repeat::Monthly, &[], "09:00");
        assert_eq!(
            next_after(&first_of_month, &at("2026-12-09T10:00")),
            Some(at("2027-01-01T09:00"))
        );
    }

    #[test]
    fn a_time_skipped_by_daylight_saving_moves_later() {
        // Clocks go from 01:00 to 02:00 in London on Sunday 28 March 2027.
        let daily = schedule(Repeat::Daily, &[], "01:30");
        assert_eq!(
            next_after(&daily, &at("2027-03-27T12:00")),
            Some(at("2027-03-28T02:30"))
        );
    }

    #[test]
    fn due_on_time_missed_or_not_yet() {
        let daily = schedule(Repeat::Daily, &[], "18:00");
        let since = at("2026-12-09T17:59");
        assert!(matches!(
            check(&daily, &since, &at("2026-12-09T17:59:30")),
            Due::NotYet { .. }
        ));
        assert_eq!(
            check(&daily, &since, &at("2026-12-09T18:00:20")),
            Due::OnTime {
                at: at("2026-12-09T18:00")
            }
        );
        assert_eq!(
            check(&daily, &since, &at("2026-12-09T19:30")),
            Due::Missed {
                at: at("2026-12-09T18:00"),
                catch_up: true
            }
        );
    }

    #[test]
    fn a_week_off_runs_a_daily_task_once() {
        let daily = schedule(Repeat::Daily, &[], "18:00");
        let due = check(&daily, &at("2026-12-01T12:00"), &at("2026-12-08T09:00"));
        assert_eq!(
            due,
            Due::Missed {
                at: at("2026-12-07T18:00"),
                catch_up: true
            }
        );
        assert!(due.should_run());
    }

    #[test]
    fn without_catch_up_a_missed_run_is_skipped() {
        let mut daily = schedule(Repeat::Daily, &[], "18:00");
        daily.catch_up = false;
        let due = check(&daily, &at("2026-12-09T12:00"), &at("2026-12-09T20:00"));
        assert!(!due.should_run());
    }
}
