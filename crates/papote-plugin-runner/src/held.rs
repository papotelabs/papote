//! The time a call's clocks do not count. While the runner waits for the core to answer a
//! `grant.ask`, the person may take minutes over a card, and "the call waits, with its timeout
//! paused" (wiki: Plugin sandbox › Refusals and the card, step 2).
//!
//! [`Held`] adds up the time spent in such waits, for the runner's life; a [`Budget`] is one
//! call's allowance, measured against it. Both clocks of a call read [`Budget::remaining`]: the
//! epoch deadline's callback, which ends guest code that runs past it, and the wait of
//! [`crate::plugin::Plugin::handle`], which ends a call that waits on the host past it.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The time held so far. A component is single-threaded, so holds do not overlap in practice;
/// nested ones are counted once all the same.
#[derive(Debug, Default)]
pub struct Held(Mutex<Inner>);

#[derive(Debug, Default)]
struct Inner {
    /// The time of the holds that ended.
    total: Duration,
    /// How many holds are open.
    open: usize,
    /// When the first of the open holds began.
    since: Option<Instant>,
}

impl Held {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The time held so far, a hold under way included: it grows with the clock while one is
    /// open, so a budget's end moves with it.
    pub fn total(&self) -> Duration {
        let inner = self.inner();
        inner.total + inner.since.map_or(Duration::ZERO, |s| s.elapsed())
    }

    /// Stops the clocks of the call under way until the guard is dropped (the wait ended,
    /// answered or not, or the call dropped).
    pub fn hold(&self) -> Holding<'_> {
        let mut inner = self.inner();
        if inner.open == 0 {
            inner.since = Some(Instant::now());
        }
        inner.open += 1;
        Holding(self)
    }

    /// Whether a hold is open now.
    #[cfg(test)]
    pub fn holding(&self) -> bool {
        self.inner().open > 0
    }
}

/// An open hold of [`Held`].
#[must_use = "the clocks run again when the guard is dropped"]
pub struct Holding<'a>(&'a Held);

impl Drop for Holding<'_> {
    fn drop(&mut self) {
        let mut inner = self.0.inner();
        inner.open = inner.open.saturating_sub(1);
        if inner.open == 0
            && let Some(since) = inner.since.take()
        {
            inner.total += since.elapsed();
        }
    }
}

/// One call's allowance: `limit` from its start, plus whatever was held since.
#[derive(Debug, Clone, Copy)]
pub struct Budget {
    started: Instant,
    limit: Duration,
    /// [`Held::total`] when the call began.
    held_from: Duration,
}

impl Budget {
    /// A call that begins now, with `limit`.
    pub fn new(limit: Duration, held: &Held) -> Self {
        Self {
            started: Instant::now(),
            limit,
            held_from: held.total(),
        }
    }

    /// What is left of the allowance, with `extra` beyond the limit; zero once spent.
    pub fn remaining(&self, held: &Held, extra: Duration) -> Duration {
        let paused = held.total().saturating_sub(self.held_from);
        (self.started + self.limit + extra + paused).saturating_duration_since(Instant::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hold_moves_the_end_of_a_budget_by_its_length() {
        let held = Held::default();
        let budget = Budget::new(Duration::from_millis(100), &held);
        {
            let _paused = held.hold();
            let _nested = held.hold();
            std::thread::sleep(Duration::from_millis(200));
            assert!(
                budget.remaining(&held, Duration::ZERO) > Duration::from_millis(50),
                "the budget does not run while held"
            );
        }
        assert!(held.total() >= Duration::from_millis(200));
        let left = budget.remaining(&held, Duration::ZERO);
        assert!(left > Duration::from_millis(50), "{left:?}");
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(budget.remaining(&held, Duration::ZERO), Duration::ZERO);
        assert!(budget.remaining(&held, Duration::from_secs(1)) > Duration::ZERO);
    }

    #[test]
    fn a_budget_begun_after_a_hold_does_not_count_it() {
        let held = Held::default();
        drop(held.hold());
        std::thread::sleep(Duration::from_millis(20));
        let budget = Budget::new(Duration::from_millis(10), &held);
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(budget.remaining(&held, Duration::ZERO), Duration::ZERO);
    }
}
