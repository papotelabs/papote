//! When an automation is next due (wiki: Automated notes › Triggers and the schedule): pure
//! arithmetic over instants, the time zone read through [`LocalZone`], so tests fix both.
//!
//! - **Manual** and **At Papote start** have no due time: the first runs on **Run now** only,
//!   the second once per start of the server, which the scheduler counts itself.
//! - **Every N hours** is due N hours after the instant it is computed from: the start of the
//!   run its last due time started.
//! - **Daily at HH:MM** is due at the next HH:MM of this computer's local time
//!   ([`next_daily`]).
//!
//! The scheduler keeps one due time per automation and looks at it again and again
//! ([`look`]). A due time that came is handed back **once**, however long ago it came and
//! however many periods passed since, and the next is computed from now: that is the whole
//! catch-up after Papote was closed. **Run now** never comes here, so it moves no due time.

use super::{Trigger, parse_time_of_day};
use crate::time::Timestamp;

const MINUTE_MS: i64 = 60_000;
const HOUR_MS: i64 = 60 * MINUTE_MS;
const DAY_MS: i64 = 24 * HOUR_MS;

/// A clock found this far behind the last look was set back (by the person, or a large
/// correction): a daily time is then computed again from now. Less is the clock's usual
/// adjustment, which must not bring back a time that just ran.
pub const CLOCK_SET_BACK_MS: i64 = MINUTE_MS;

/// This computer's local time, as far as a schedule needs it. The server reads the system's
/// zone at each call, so a zone changed while Papote runs counts from the next look.
pub trait LocalZone: Send + Sync {
    /// The offset of local time from UTC in force at `at`, in seconds, east positive.
    fn offset_seconds(&self, at: Timestamp) -> i32;
}

/// One offset for ever (`FixedOffset(0)` is UTC): a server without a zone, and tests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FixedOffset(pub i32);

impl LocalZone for FixedOffset {
    fn offset_seconds(&self, _at: Timestamp) -> i32 {
        self.0
    }
}

impl Trigger {
    /// Whether it has a due time the scheduler keeps: every N hours, daily.
    pub fn is_periodic(&self) -> bool {
        matches!(self, Self::Every { .. } | Self::Daily { .. })
    }
}

/// When `trigger` is next due, computed from `from` (now, or the start of the run its last
/// due time started), strictly after it. `None` for a trigger that has no due time: manual
/// and at start.
pub fn next_due(trigger: &Trigger, from: Timestamp, zone: &dyn LocalZone) -> Option<Timestamp> {
    match trigger {
        Trigger::Manual | Trigger::Start => None,
        Trigger::Every { hours } => Some(Timestamp(
            from.0.saturating_add(i64::from(*hours) * HOUR_MS),
        )),
        Trigger::Daily { at } => {
            let (hour, minute) = parse_time_of_day(at)?;
            Some(next_daily(from, hour, minute, zone))
        }
    }
}

/// The first instant after `from` at which the local clock reads `hour:minute`. On a day the
/// clock jumps over that time (the start of summer time), the instant of the jump: the first
/// minute after it. On a day the clock reads it twice (the end of summer time), the first of
/// the two, and the second is not a due time.
pub fn next_daily(from: Timestamp, hour: u8, minute: u8, zone: &dyn LocalZone) -> Timestamp {
    let of_day = of_day(hour, minute);
    let day = (from.0 + offset_ms(zone, from.0)).div_euclid(DAY_MS);
    // The local days around `from`, in order: the first whose time is after it.
    ((day - 1)..=(day + 2))
        .map(|day| instant_of(day * DAY_MS + of_day, zone))
        .find(|at| *at > from.0)
        .map_or(Timestamp(from.0.saturating_add(DAY_MS)), Timestamp)
}

/// `hour:minute` as milliseconds into a day.
fn of_day(hour: u8, minute: u8) -> i64 {
    (i64::from(hour) * 60 + i64::from(minute)) * MINUTE_MS
}

fn offset_ms(zone: &dyn LocalZone, at: i64) -> i64 {
    i64::from(zone.offset_seconds(Timestamp(at))) * 1000
}

/// The instant at which the local clock reads `wall` (a local date and time, counted in
/// milliseconds as if it were UTC): the first when it reads it twice, the instant of the
/// jump when it never does.
fn instant_of(wall: i64, zone: &dyn LocalZone) -> i64 {
    let about = wall - offset_ms(zone, wall);
    // A zone changes its offset rarely: the one in force at `wall` is that of a day before
    // it, of about then, or of a day after it.
    let instants = [about - DAY_MS, about, about + DAY_MS].map(|at| wall - offset_ms(zone, at));
    let reads_wall = |at: &i64| at + offset_ms(zone, *at) == wall;
    if let Some(at) = instants.iter().copied().filter(reads_wall).min() {
        return at;
    }
    // No instant reads `wall`: the clock jumped over it, between the earliest and the latest
    // of these. The jump is the first instant with the offset in force after it.
    let mut before = instants.iter().copied().fold(i64::MAX, i64::min);
    let mut after = instants.iter().copied().fold(i64::MIN, i64::max);
    let ahead = offset_ms(zone, after);
    while after - before > 1 {
        let middle = before + (after - before) / 2;
        if offset_ms(zone, middle) == ahead {
            after = middle;
        } else {
            before = middle;
        }
    }
    after
}

/// What a look remembers for the next one: when it looked, and what the local clock read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    /// The instant of the look.
    pub at: Timestamp,
    /// The local date and time then, counted in milliseconds as if it were UTC.
    pub wall: i64,
}

impl Seen {
    /// What a look at `now` remembers.
    pub fn at(now: Timestamp, zone: &dyn LocalZone) -> Self {
        Self {
            at: now,
            wall: now.0 + offset_ms(zone, now.0),
        }
    }
}

/// What one look at an approved automation's schedule finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    /// The due time that came, at or before now: to run now, or to skip when its last run is
    /// still going. One at most, however many periods passed since.
    pub came_due: Option<Timestamp>,
    /// The due time to keep from here on; `None` for a trigger that has none.
    pub next_due: Option<Timestamp>,
    /// What to give the next look as `last`.
    pub seen: Seen,
}

/// Whether the zone changed since the look `last`: its offset for that instant, read now, is
/// not the one that look saw. A summer time change is in the zone's rules, so it reads the
/// same; a computer moved to another zone does not.
fn zone_moved(last: Seen, zone: &dyn LocalZone) -> bool {
    last.at.0 + offset_ms(zone, last.at.0) != last.wall
}

/// Whether the zone, as it reads now, no longer puts the kept daily time at `of_day`
/// (milliseconds into a day): it was computed to read that, so a zone whose offset changed
/// for that instant only (the same offset at the last look, another for the kept time) moved
/// it. A kept time a summer time jump moved off `of_day` reads so too, which the caller tells
/// apart by computing it again.
fn kept_moved(kept: Timestamp, of_day: i64, zone: &dyn LocalZone) -> bool {
    (kept.0 + offset_ms(zone, kept.0)).rem_euclid(DAY_MS) != of_day
}

/// Whether a local clock that read `from_wall`, then `to_wall`, read or jumped over
/// `of_day` (milliseconds into a day) in between.
fn passed(from_wall: i64, to_wall: i64, of_day: i64) -> bool {
    (to_wall - of_day).div_euclid(DAY_MS) > (from_wall - of_day).div_euclid(DAY_MS)
}

/// Looks at the schedule of an approved automation at `now`.
///
/// `kept` is the due time the store holds, `None` when it has none yet (just approved): it
/// is then due from now on, never at once. `last` is what the last look remembered, `None`
/// at the first look since the server started: a kept time that passed while Papote was
/// closed has then come due, once.
///
/// A kept time at or before now has come due: also after the computer slept through it, or
/// its clock was set past it (the first minute after it).
///
/// A daily time is this computer's local time, so it is computed again:
/// - when the zone changed since the last look (the kept time is no longer the next HH:MM):
///   a local clock the change moved over HH:MM has it come due now, and the next is computed
///   from now;
/// - when the clock was set back by [`CLOCK_SET_BACK_MS`] or more: from now, so HH:MM comes
///   again;
/// - at the first look, when it is still ahead: from now, for a zone changed while Papote
///   was closed.
pub fn look(
    trigger: &Trigger,
    kept: Option<Timestamp>,
    last: Option<Seen>,
    now: Timestamp,
    zone: &dyn LocalZone,
) -> Look {
    let fresh = |from: Timestamp| next_due(trigger, from, zone);
    let seen = Seen::at(now, zone);
    let ahead = |next_due: Option<Timestamp>| Look {
        came_due: None,
        next_due,
        seen,
    };
    let came = |due: Timestamp| Look {
        came_due: Some(due),
        next_due: fresh(now),
        seen,
    };
    let Some(kept) = kept.filter(|_| trigger.is_periodic()) else {
        return ahead(fresh(now));
    };
    if let Trigger::Daily { at } = trigger {
        let at_ms = parse_time_of_day(at).map(|(hour, minute)| of_day(hour, minute));
        // A zone that reads another offset for the last look's instant than it did then, or
        // that no longer reads the trigger's time at the kept one: a clock stepped back a
        // little moves neither, and must not make the time that just ran look ahead again.
        let moved = |last: Seen| {
            zone_moved(last, zone) || at_ms.is_some_and(|ms| kept_moved(kept, ms, zone))
        };
        match last {
            None if kept > now => return ahead(fresh(now)),
            None => {}
            Some(last) if now.0.saturating_add(CLOCK_SET_BACK_MS) <= last.at.0 => {
                return ahead(fresh(now));
            }
            Some(last) if moved(last) && fresh(last.at) != Some(kept) => {
                let jumped_over = at_ms.is_some_and(|ms| passed(last.wall, seen.wall, ms));
                return if jumped_over {
                    came(now)
                } else {
                    ahead(fresh(now))
                };
            }
            Some(_) => {}
        }
    }
    if kept <= now {
        came(kept)
    } else {
        ahead(Some(kept))
    }
}

#[cfg(test)]
#[path = "schedule_tests.rs"]
mod tests;
