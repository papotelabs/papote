//! When to start the sidecar again after it stopped or failed to start.
//!
//! Pure: it is told how long the last run lasted and answers with a delay or "give up". A
//! sidecar that ran a while (`healthy_after`) is forgiven its earlier failures, so a crash an
//! hour in restarts at the first delay; one that keeps dying at once stops after
//! `max_failures` tries, and the window says so instead of looping forever.

use std::time::Duration;

/// The restart rule. [`RestartPolicy::default`] is what the app uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestartPolicy {
    /// Delay before the n-th consecutive restart; the last entry repeats.
    pub delays: Vec<Duration>,
    /// Consecutive failures after which no restart is tried.
    pub max_failures: u32,
    /// A run at least this long resets the failure count.
    pub healthy_after: Duration,
    failures: u32,
}

/// The next step after a stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Start again after this delay.
    RestartAfter(Duration),
    /// Stop trying.
    GiveUp,
}

impl Default for RestartPolicy {
    fn default() -> Self {
        Self::new(
            [250, 500, 1000, 2000, 4000]
                .into_iter()
                .map(Duration::from_millis)
                .collect(),
            5,
            Duration::from_secs(60),
        )
    }
}

impl RestartPolicy {
    /// A policy with no failures yet. `delays` must not be empty (an empty list restarts at
    /// once).
    pub fn new(delays: Vec<Duration>, max_failures: u32, healthy_after: Duration) -> Self {
        Self {
            delays,
            max_failures,
            healthy_after,
            failures: 0,
        }
    }

    /// Forgets the failures counted: a Retry starts over at the first delay.
    pub fn reset(&mut self) {
        self.failures = 0;
    }

    /// Records a stop. `ran_for` is `None` when the start itself failed (no ready line).
    pub fn after_stop(&mut self, ran_for: Option<Duration>) -> Next {
        if ran_for.is_some_and(|d| d >= self.healthy_after) {
            self.failures = 0;
        }
        self.failures = self.failures.saturating_add(1);
        if self.failures > self.max_failures {
            return Next::GiveUp;
        }
        let i = usize::try_from(self.failures - 1).unwrap_or(usize::MAX);
        let delay = self
            .delays
            .get(i)
            .or(self.delays.last())
            .copied()
            .unwrap_or_default();
        Next::RestartAfter(delay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn policy() -> RestartPolicy {
        RestartPolicy::new(vec![ms(10), ms(20), ms(40)], 4, Duration::from_secs(60))
    }

    #[test]
    fn backs_off_then_gives_up() {
        let mut p = policy();
        assert_eq!(p.after_stop(None), Next::RestartAfter(ms(10)));
        assert_eq!(p.after_stop(Some(ms(5))), Next::RestartAfter(ms(20)));
        assert_eq!(p.after_stop(None), Next::RestartAfter(ms(40)));
        assert_eq!(p.after_stop(None), Next::RestartAfter(ms(40)));
        assert_eq!(p.after_stop(None), Next::GiveUp);
        assert_eq!(p.after_stop(None), Next::GiveUp);
    }

    #[test]
    fn a_long_run_forgives_earlier_failures() {
        let mut p = policy();
        for _ in 0..3 {
            p.after_stop(None);
        }
        assert_eq!(
            p.after_stop(Some(Duration::from_secs(3600))),
            Next::RestartAfter(ms(10))
        );
        assert_eq!(p.after_stop(None), Next::RestartAfter(ms(20)));
    }

    #[test]
    fn default_gives_up_after_five_quick_failures() {
        let mut p = RestartPolicy::default();
        let mut waited = Duration::ZERO;
        for _ in 0..5 {
            match p.after_stop(None) {
                Next::RestartAfter(d) => waited += d,
                Next::GiveUp => panic!("gave up too soon"),
            }
        }
        assert_eq!(p.after_stop(None), Next::GiveUp);
        assert!(waited < Duration::from_secs(10), "{waited:?}");
    }
}
