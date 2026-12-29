//! Whether a bell entry is pushed to a browser: the `desktop` outcome of `reactionTo` in
//! `shell/src/state/notificationRules.ts`, for a browser that is not in front (the front one is
//! held back apart, [`super::devices`]). Pure: the time is given.
//!
//! - Already read: no.
//! - A refusal notice (a plugin refused something outside any tool call): no, whatever the prefs;
//!   the bell and Activity keep it ([`quiet_notice`], the shell's `quietNotice`).
//! - The workspace's level: bell only stops everything; needs me lets `needs-you` alone.
//! - The kind must be one the browser wants (its desktop switch).
//! - Do not disturb stops it, `needs-you` included, as it stops a desktop notification: until
//!   `dndUntil`, or every night from 22:00 to 08:00 in the browser's time zone.

use papote_core::notification::{Notification, NotificationKind};
use papote_core::push::{MAX_TIME_ZONE, PushPrefs, PushWorkspaceLevel};
use papote_core::time::Timestamp;

/// The nightly hours, in the browser's time zone: from 22:00 to 08:00.
pub const NIGHT_FROM: i8 = 22;
/// See [`NIGHT_FROM`].
pub const NIGHT_TO: i8 = 8;

/// Whether `entry` is pushed under `prefs` at `now`.
pub fn wants(entry: &Notification, prefs: &PushPrefs, now: Timestamp) -> bool {
    if entry.read || quiet_notice(entry) {
        return false;
    }
    let level = entry
        .workspace
        .as_ref()
        .and_then(|w| prefs.workspaces.get(w));
    match level {
        Some(PushWorkspaceLevel::BellOnly) => return false,
        Some(PushWorkspaceLevel::NeedsMe) if entry.kind != NotificationKind::NeedsYou => {
            return false;
        }
        _ => {}
    }
    prefs.kinds.contains(&entry.kind) && !dnd_active(prefs, now)
}

/// Whether `entry` is a `notice` that a plugin was refused something outside any tool call: no
/// failure of the person's and nothing they wait on, so it is never pushed. A missing program or
/// a locked secret store is something to mend, and goes by the other rules.
pub fn quiet_notice(entry: &Notification) -> bool {
    entry.kind == NotificationKind::Notice
        && entry.refused.is_some()
        && entry.program_missing.is_none()
        && !entry.secret_store_locked
}

/// Whether Do not disturb holds at `now`: before `dndUntil`, or in the nightly hours.
pub fn dnd_active(prefs: &PushPrefs, now: Timestamp) -> bool {
    let manual = prefs.dnd_until.is_some_and(|until| now.0 < until.0);
    manual || (prefs.nightly && in_night(&prefs.time_zone, now))
}

/// Whether `now` is in the nightly hours in the zone `zone`. Zones load from the host's database,
/// else jiff's bundled copy (the `tzdb-bundle-always` feature), so a host without tzdata knows
/// them; an unknown zone is refused at `push.subscribe` and `push.updatePrefs`. One saved that
/// no longer loads (dropped from a later database) keeps its night in UTC: the push still goes.
fn in_night(zone: &str, now: Timestamp) -> bool {
    let tz = jiff::tz::TimeZone::get(zone).unwrap_or(jiff::tz::TimeZone::UTC);
    let Ok(at) = jiff::Timestamp::from_millisecond(now.0) else {
        return false;
    };
    let hour = at.to_zoned(tz).hour();
    !(NIGHT_TO..NIGHT_FROM).contains(&hour)
}

/// Whether `zone` is an IANA time zone this server knows.
pub fn known_time_zone(zone: &str) -> bool {
    !zone.is_empty() && zone.len() <= MAX_TIME_ZONE && jiff::tz::TimeZone::get(zone).is_ok()
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
