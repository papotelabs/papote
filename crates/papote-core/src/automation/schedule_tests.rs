// Test helpers panic on a broken setup: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::time::parse_rfc3339;

fn t(text: &str) -> Timestamp {
    Timestamp(parse_rfc3339(text).unwrap())
}

/// A zone as the offsets it takes: each from an instant on, in order.
struct Zone(Vec<(i64, i32)>);

impl LocalZone for Zone {
    fn offset_seconds(&self, at: Timestamp) -> i32 {
        let in_force = self.0.iter().rev().find(|(from, _)| at.0 >= *from);
        in_force.map_or(self.0[0].1, |(_, offset)| *offset)
    }
}

/// Paris in 2026: summer time from 29 March 02:00 (read 03:00) to 25 October 03:00 (read
/// 02:00).
fn paris() -> Zone {
    Zone(vec![
        (i64::MIN, 3600),
        (t("2026-03-29T01:00:00Z").0, 7200),
        (t("2026-10-25T01:00:00Z").0, 3600),
    ])
}

fn daily(at: &str) -> Trigger {
    Trigger::Daily { at: at.to_owned() }
}

const EVERY_6: Trigger = Trigger::Every { hours: 6 };

#[test]
fn manual_and_start_are_never_due_and_every_is_due_n_hours_on() {
    let zone = FixedOffset(0);
    let now = t("2026-01-10T05:00:00Z");
    assert_eq!(next_due(&Trigger::Manual, now, &zone), None);
    assert_eq!(next_due(&Trigger::Start, now, &zone), None);
    assert_eq!(
        next_due(&EVERY_6, now, &zone),
        Some(t("2026-01-10T11:00:00Z"))
    );
    // A stale due time kept for a trigger that has none is dropped, and nothing comes due.
    let seen = look(&Trigger::Manual, Some(Timestamp(1)), None, now, &zone);
    assert_eq!((seen.came_due, seen.next_due), (None, None));
    assert!(EVERY_6.is_periodic() && daily("07:30").is_periodic());
    assert!(!Trigger::Manual.is_periodic() && !Trigger::Start.is_periodic());
}

#[test]
fn daily_is_the_next_local_hh_mm_strictly_after() {
    let zone = paris();
    let next = |from: &str| next_due(&daily("07:30"), t(from), &zone);
    // 06:00 in Paris: today's is ahead.
    assert_eq!(
        next("2026-01-10T05:00:00Z"),
        Some(t("2026-01-10T06:30:00Z"))
    );
    // At 07:30 itself, and after it: tomorrow's.
    assert_eq!(
        next("2026-01-10T06:30:00Z"),
        Some(t("2026-01-11T06:30:00Z"))
    );
    // 00:30 in Paris on the 11th, still the 10th in UTC: the local day counts.
    assert_eq!(
        next("2026-01-10T23:30:00Z"),
        Some(t("2026-01-11T06:30:00Z"))
    );
    // In summer the same local time is an hour earlier in UTC.
    assert_eq!(
        next("2026-07-01T12:00:00Z"),
        Some(t("2026-07-02T05:30:00Z"))
    );
}

#[test]
fn a_time_the_clock_jumps_over_runs_at_the_first_minute_after_it() {
    let zone = paris();
    let trigger = daily("02:30");
    // 29 March has no 02:30 in Paris: the clock reads 03:00 right after 01:59.
    let jump = t("2026-03-29T01:00:00Z");
    assert_eq!(
        next_due(&trigger, t("2026-03-28T12:00:00Z"), &zone),
        Some(jump)
    );
    // The day after, 02:30 exists again, in summer time.
    assert_eq!(
        next_due(&trigger, jump, &zone),
        Some(t("2026-03-30T00:30:00Z"))
    );
}

#[test]
fn a_time_the_clock_reads_twice_is_due_once() {
    let zone = paris();
    let trigger = daily("02:30");
    // 25 October reads 02:30 twice in Paris: the first, in summer time, is the due time.
    let first = t("2026-10-25T00:30:00Z");
    assert_eq!(
        next_due(&trigger, t("2026-10-24T12:00:00Z"), &zone),
        Some(first)
    );
    // Then tomorrow's, in winter time: never the second 02:30 of the same night.
    assert_eq!(
        next_due(&trigger, first, &zone),
        Some(t("2026-10-26T01:30:00Z"))
    );
}

#[test]
fn nothing_kept_is_due_from_now_on_never_at_once() {
    let zone = paris();
    let now = t("2026-01-10T09:00:00Z");
    let seen = look(&daily("07:30"), None, None, now, &zone);
    // Approved at 10:00 in Paris: today's 07:30 passed before it existed.
    assert_eq!(seen.came_due, None);
    assert_eq!(seen.next_due, Some(t("2026-01-11T06:30:00Z")));
    assert_eq!(seen.seen.at, now);
    let seen = look(&EVERY_6, None, None, now, &zone);
    assert_eq!(
        (seen.came_due, seen.next_due),
        (None, Some(t("2026-01-10T15:00:00Z")))
    );
}

#[test]
fn every_is_caught_up_once_however_many_were_missed() {
    let zone = FixedOffset(0);
    let kept = t("2026-01-10T12:00:00Z");
    // Papote closed for four days: sixteen periods passed.
    let now = t("2026-01-14T13:00:00Z");
    let seen = look(&EVERY_6, Some(kept), None, now, &zone);
    assert_eq!(seen.came_due, Some(kept));
    assert_eq!(seen.next_due, Some(t("2026-01-14T19:00:00Z")));
    // The next look has nothing left to catch up.
    let again = look(
        &EVERY_6,
        seen.next_due,
        Some(seen.seen),
        Timestamp(now.0 + 1),
        &zone,
    );
    assert_eq!((again.came_due, again.next_due), (None, seen.next_due));
    // One still ahead at start is kept as it is.
    let early = look(&EVERY_6, Some(kept), None, t("2026-01-10T08:00:00Z"), &zone);
    assert_eq!((early.came_due, early.next_due), (None, Some(kept)));
}

#[test]
fn daily_is_caught_up_once_for_today_or_for_yesterday_when_today_is_ahead() {
    let zone = paris();
    let trigger = daily("07:30");
    // Today's 07:30 passed while Papote was closed: one run, then tomorrow's.
    let today = t("2026-01-10T06:30:00Z");
    let seen = look(
        &trigger,
        Some(today),
        None,
        t("2026-01-10T09:00:00Z"),
        &zone,
    );
    assert_eq!(seen.came_due, Some(today));
    assert_eq!(seen.next_due, Some(t("2026-01-11T06:30:00Z")));
    // Started at 06:00 with yesterday's missed (and the day before's): one run now, and
    // today's 07:30 is the next.
    let old = t("2026-01-08T06:30:00Z");
    let seen = look(&trigger, Some(old), None, t("2026-01-10T05:00:00Z"), &zone);
    assert_eq!(seen.came_due, Some(old));
    assert_eq!(seen.next_due, Some(today));
}

#[test]
fn a_daily_time_is_computed_again_after_a_zone_change() {
    let trigger = daily("07:30");
    let (london, athens) = (FixedOffset(0), FixedOffset(7200));
    // Tuesday's 07:30 in Paris is kept; the last look was on Monday at 13:00 there.
    let kept = t("2026-01-13T06:30:00Z");
    let last = Seen::at(t("2026-01-12T12:00:00Z"), &paris());
    let now = t("2026-01-12T12:00:30Z");
    let same = look(&trigger, Some(kept), Some(last), now, &paris());
    assert_eq!((same.came_due, same.next_due), (None, Some(kept)));
    // The computer moves to London: its clock went back an hour, over no 07:30, and
    // Tuesday's is an hour later.
    let west = look(&trigger, Some(kept), Some(last), now, &london);
    assert_eq!(
        (west.came_due, west.next_due),
        (None, Some(t("2026-01-13T07:30:00Z")))
    );
    // To Athens instead: an hour forward, over no 07:30 either, and Tuesday's is earlier.
    let east = look(&trigger, Some(kept), Some(last), now, &athens);
    assert_eq!(
        (east.came_due, east.next_due),
        (None, Some(t("2026-01-13T05:30:00Z")))
    );
    // To Athens on Tuesday at 06:44 in Paris: the clock then reads 07:45, having jumped
    // over 07:30, which runs at the first look after it.
    let last = Seen::at(t("2026-01-13T05:44:30Z"), &paris());
    let now = t("2026-01-13T05:45:00Z");
    let skipped = look(&trigger, Some(kept), Some(last), now, &athens);
    assert_eq!(skipped.came_due, Some(now));
    assert_eq!(skipped.next_due, Some(t("2026-01-14T05:30:00Z")));
    // Closed in Paris, opened in London before the kept time: computed again from now.
    let opened = look(
        &trigger,
        Some(kept),
        None,
        t("2026-01-13T06:00:00Z"),
        &london,
    );
    assert_eq!(
        (opened.came_due, opened.next_due),
        (None, Some(t("2026-01-13T07:30:00Z")))
    );
}

#[test]
fn a_clock_set_back_brings_the_daily_time_again_and_its_usual_adjustment_does_not() {
    let zone = paris();
    let trigger = daily("07:30");
    // It ran today, a moment after 07:30; tomorrow's is kept.
    let ran = Seen::at(t("2026-01-10T06:30:00.100Z"), &zone);
    let kept = t("2026-01-11T06:30:00Z");
    // The clock steps 200 ms back, before 07:30: today's must not run twice.
    let adjusted = look(
        &trigger,
        Some(kept),
        Some(ran),
        t("2026-01-10T06:29:59.900Z"),
        &zone,
    );
    assert_eq!((adjusted.came_due, adjusted.next_due), (None, Some(kept)));
    // The clock then reads 07:30 again: today's ran already, and is not run a second time.
    let crossed = look(
        &trigger,
        adjusted.next_due,
        Some(adjusted.seen),
        t("2026-01-10T06:30:00.050Z"),
        &zone,
    );
    assert_eq!((crossed.came_due, crossed.next_due), (None, Some(kept)));
    // Nor after a step back of just under a minute.
    let almost = Seen::at(t("2026-01-10T06:29:00.101Z"), &zone);
    let back = look(&trigger, Some(kept), Some(ran), almost.at, &zone);
    assert_eq!((back.came_due, back.next_due), (None, Some(kept)));
    let again = look(
        &trigger,
        back.next_due,
        Some(back.seen),
        t("2026-01-10T06:30:00.200Z"),
        &zone,
    );
    assert_eq!((again.came_due, again.next_due), (None, Some(kept)));
    // A step back of exactly a minute is a clock set back: 07:30 is ahead again.
    let minute = look(
        &trigger,
        Some(kept),
        Some(ran),
        t("2026-01-10T06:29:00.100Z"),
        &zone,
    );
    assert_eq!(minute.came_due, None);
    assert_eq!(minute.next_due, Some(t("2026-01-10T06:30:00Z")));
    // The person sets it two hours back: 07:30 is ahead again.
    let now = t("2026-01-10T04:30:00Z");
    let set_back = look(&trigger, Some(kept), Some(ran), now, &zone);
    assert_eq!(set_back.came_due, None);
    assert_eq!(set_back.next_due, Some(t("2026-01-10T06:30:00Z")));
    assert_eq!(set_back.seen, Seen::at(now, &zone));
    // Set forward past the kept time (or asleep through it): it came due.
    let forward = look(
        &trigger,
        Some(kept),
        Some(ran),
        t("2026-01-11T08:00:00Z"),
        &zone,
    );
    assert_eq!(forward.came_due, Some(kept));
    assert_eq!(forward.next_due, Some(t("2026-01-12T06:30:00Z")));
}

#[test]
fn a_summer_time_change_between_two_looks_moves_no_daily_time() {
    let zone = paris();
    let trigger = daily("07:30");
    // Saturday evening before the change, and Sunday after it: the kept time was computed
    // with the zone's rules, so it stands.
    let kept = t("2026-03-29T05:30:00Z");
    let last = Seen::at(t("2026-03-28T20:00:00Z"), &zone);
    let after = look(
        &trigger,
        Some(kept),
        Some(last),
        t("2026-03-29T02:00:00Z"),
        &zone,
    );
    assert_eq!((after.came_due, after.next_due), (None, Some(kept)));
}

#[test]
fn a_zone_change_that_keeps_the_last_looks_offset_still_moves_the_daily_time() {
    let trigger = daily("07:30");
    // Kept in Paris on Saturday evening: Sunday's 07:30 is in summer time, 05:30 UTC.
    let kept = t("2026-03-29T05:30:00Z");
    let last = Seen::at(t("2026-03-28T20:00:00Z"), &paris());
    // The computer moves to a fixed UTC+01: the same offset as Paris on Saturday evening,
    // but Sunday's 07:30 is now 06:30 UTC, and 05:30 UTC would read 06:30.
    let fixed = FixedOffset(3600);
    let moved = look(
        &trigger,
        Some(kept),
        Some(last),
        t("2026-03-28T20:00:30Z"),
        &fixed,
    );
    assert_eq!(
        (moved.came_due, moved.next_due),
        (None, Some(t("2026-03-29T06:30:00Z")))
    );
}
