//! The plugin's timers, `papote:plugin/timers` (wiki: Plugin runtime › As built: timers): the
//! way a component acts on its own clock, such as feeding a log while no one calls it.
//!
//! A component runs only inside a call, one at a time. So a timer does not run plugin code by
//! itself: when one is due, the runner's loop ([`crate::serve`]) hands the component the
//! notification [`TIMER`] `{ "id": … }` through `rpc.handle`, between the core's messages, as
//! one more message. What the component pushes while handling it goes out as from any call.
//!
//! - **Repeating**, every `every` from when it was set; setting an id again changes it and
//!   starts its period again. A plugin wanting one tick clears it in that tick.
//! - **Skipped, not queued:** a tick due while the component is busy is delivered once when it
//!   is free, and the next one comes a whole period after that. A slow tick never piles up.
//! - **The core's messages go first** when both are ready: a timer never delays a call.
//! - **Bounded:** at most [`MAX_TIMERS`], each at least [`MIN_EVERY_MS`] apart, ids as a
//!   handler's name. A tick is a call bounded by the handler limit, like any notification.
//! - **Lost with the instance:** they belong to the instance that set them; when it is started
//!   again (a timeout, a trap) they are cleared, and they end with the runner (Reload, the idle
//!   stop). A tick is not a use for the idle stop, which the host never sees: a plugin kept
//!   busy only by its timers still stops when nothing else needs it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::json;

/// The notification a due timer delivers, `{ "id": … }`.
pub const TIMER: &str = "papote/timer";
/// The shortest period, in milliseconds: 20 ticks a second per timer at most.
pub const MIN_EVERY_MS: u32 = 50;
/// The most timers a plugin holds at once.
pub const MAX_TIMERS: usize = 16;
/// The longest id, in bytes.
const MAX_ID: usize = 64;

/// The timers of the running instance. Shared by the import (which sets them, inside a call)
/// and the loop (which delivers them, between calls); cloning shares them.
#[derive(Clone, Default)]
pub struct Timers(Arc<Mutex<BTreeMap<String, Timer>>>);

struct Timer {
    every: Duration,
    next: Instant,
}

impl Timers {
    /// Sets timer `id` to tick every `every_ms` milliseconds, the first one `every_ms` after
    /// `now`. Refused, with the reason, for a bad id, a period under [`MIN_EVERY_MS`], or a new
    /// id past [`MAX_TIMERS`].
    pub fn set(&self, id: &str, every_ms: u32, now: Instant) -> Result<(), String> {
        check_id(id)?;
        if every_ms < MIN_EVERY_MS {
            return Err(format!(
                "a timer ticks at most every {MIN_EVERY_MS} ms, not every {every_ms}"
            ));
        }
        let mut timers = self.lock();
        if !timers.contains_key(id) && timers.len() >= MAX_TIMERS {
            return Err(format!("a plugin holds at most {MAX_TIMERS} timers"));
        }
        let every = Duration::from_millis(every_ms.into());
        timers.insert(
            id.to_owned(),
            Timer {
                every,
                next: now + every,
            },
        );
        Ok(())
    }

    /// Stops timer `id`; nothing when there is none.
    pub fn clear(&self, id: &str) {
        self.lock().remove(id);
    }

    /// Stops them all (the instance that set them is gone); how many there were.
    pub fn clear_all(&self) -> usize {
        let mut timers = self.lock();
        let count = timers.len();
        timers.clear();
        count
    }

    /// When the next tick is due, if any timer is set.
    pub fn next_due(&self) -> Option<Instant> {
        self.lock().values().map(|t| t.next).min()
    }

    /// The id of the timer most overdue at `now`, its next tick moved to a whole period after
    /// `now` (ticks missed meanwhile are skipped); none when none is due.
    pub fn take_due(&self, now: Instant) -> Option<String> {
        let mut timers = self.lock();
        let (id, timer) = timers
            .iter_mut()
            .filter(|(_, t)| t.next <= now)
            .min_by_key(|(_, t)| t.next)?;
        timer.next = now + timer.every;
        Some(id.clone())
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Timer>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The message a due timer `id` hands the component.
pub fn tick(id: &str) -> String {
    json!({ "jsonrpc": "2.0", "method": TIMER, "params": { "id": id } }).to_string()
}

/// An id follows a handler name's rule: a letter, then letters, digits, `_` or `.`; at most
/// [`MAX_ID`] bytes.
fn check_id(id: &str) -> Result<(), String> {
    let mut chars = id.chars();
    let named = id.len() <= MAX_ID
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
    if named {
        Ok(())
    } else {
        Err(format!(
            "a timer id starts with a letter and holds only letters, digits, '_' and '.' (at most {MAX_ID}): {id:.80?}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn a_timer_ticks_every_period_and_skips_what_it_missed() {
        let (timers, t0) = (Timers::default(), Instant::now());
        timers.set("tick", 100, t0).unwrap();
        assert_eq!(timers.next_due(), Some(t0 + 100 * MS));
        assert_eq!(timers.take_due(t0 + 99 * MS), None, "not due yet");
        assert_eq!(timers.take_due(t0 + 100 * MS).as_deref(), Some("tick"));
        assert_eq!(timers.take_due(t0 + 100 * MS), None, "once per period");
        // Busy for ten periods: one tick, then a whole period after it.
        let late = t0 + 1_050 * MS;
        assert_eq!(timers.take_due(late).as_deref(), Some("tick"));
        assert_eq!(timers.take_due(late), None);
        assert_eq!(timers.next_due(), Some(late + 100 * MS));
    }

    #[test]
    fn the_most_overdue_goes_first_and_cleared_ones_stop() {
        let (timers, t0) = (Timers::default(), Instant::now());
        timers.set("slow", 300, t0).unwrap();
        timers.set("fast", 50, t0).unwrap();
        let now = t0 + 400 * MS;
        assert_eq!(timers.take_due(now).as_deref(), Some("fast"));
        assert_eq!(timers.take_due(now).as_deref(), Some("slow"));
        timers.clear("fast");
        timers.clear("none");
        assert_eq!(timers.next_due(), Some(now + 300 * MS));
        assert_eq!(timers.clear_all(), 1);
        assert_eq!(timers.next_due(), None);
    }

    #[test]
    fn setting_again_changes_the_period_and_restarts_it() {
        let (timers, t0) = (Timers::default(), Instant::now());
        timers.set("tick", 1_000, t0).unwrap();
        timers.set("tick", 60, t0 + 500 * MS).unwrap();
        assert_eq!(timers.next_due(), Some(t0 + 560 * MS));
    }

    #[test]
    fn bad_ids_short_periods_and_too_many_timers_are_refused() {
        let (timers, t0) = (Timers::default(), Instant::now());
        for bad in ["", "1st", "a-b", "a b", &"a".repeat(65)] {
            assert!(timers.set(bad, 100, t0).is_err(), "{bad:?}");
        }
        let short = timers.set("tick", MIN_EVERY_MS - 1, t0).unwrap_err();
        assert!(short.contains("50 ms"), "{short}");
        for n in 0..MAX_TIMERS {
            timers.set(&format!("t{n}"), 100, t0).unwrap();
        }
        let full = timers.set("one.more", 100, t0).unwrap_err();
        assert!(full.contains("16 timers"), "{full}");
        // An id already set may still be changed.
        timers.set("t0", 200, t0).unwrap();
    }

    #[test]
    fn a_tick_is_a_notification_naming_its_timer() {
        let message: serde_json::Value = serde_json::from_str(&tick("log.tick")).unwrap();
        assert_eq!(
            message,
            json!({ "jsonrpc": "2.0", "method": "papote/timer", "params": { "id": "log.tick" } })
        );
    }
}
