//! How often a plugin may push what the shell's watchers receive (`view.event`,
//! `status.changed` and `linksChanged`) and what the server logs for it, each with a token
//! bucket of its own per plugin and workspace ([`PushRates`]). The excess is dropped, and logged once per burst.
//!
//! Generous on purpose: a view that streams batches its output (the SDK's `logAppender` sends at
//! most 20 a second), and the shell stops a view whose worker posts over 120 messages in one
//! second, so a sustained [`PER_SECOND`] with bursts of [`BURST`] never holds back a legitimate
//! view; it only keeps a looping plugin from flooding every watcher of the workspace.

use std::time::Instant;

/// Pushes of one kind a plugin may send each second, sustained.
pub const PER_SECOND: f64 = 60.0;
/// Pushes of one kind a plugin may send at once, after a quiet spell.
pub const BURST: f64 = 120.0;

/// What the host does with one push.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Relay it.
    Relay,
    /// Relay it; the `dropped` before it, since the last one relayed, were the end of a burst.
    RelayAfter {
        /// How many were dropped.
        dropped: u64,
    },
    /// Drop it; `first` when it starts a burst of drops (the one to log).
    Drop {
        /// Whether the push before it was relayed.
        first: bool,
    },
}

/// One token bucket: full at first, refilled at [`PER_SECOND`] up to [`BURST`].
#[derive(Debug)]
struct Bucket {
    tokens: f64,
    at: Option<Instant>,
    dropped: u64,
}

impl Default for Bucket {
    fn default() -> Self {
        Self {
            tokens: BURST,
            at: None,
            dropped: 0,
        }
    }
}

impl Bucket {
    fn take(&mut self, now: Instant) -> Verdict {
        if let Some(at) = self.at {
            let refill = now.saturating_duration_since(at).as_secs_f64() * PER_SECOND;
            self.tokens = (self.tokens + refill).min(BURST);
        }
        self.at = Some(now);
        if self.tokens < 1.0 {
            self.dropped = self.dropped.saturating_add(1);
            return Verdict::Drop {
                first: self.dropped == 1,
            };
        }
        self.tokens -= 1.0;
        match std::mem::take(&mut self.dropped) {
            0 => Verdict::Relay,
            dropped => Verdict::RelayAfter { dropped },
        }
    }
}

/// The kinds of push that are limited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Push {
    /// `view.event`.
    ViewEvent,
    /// `status.changed`.
    StatusChanged,
    /// `linksChanged`.
    LinksChanged,
    /// A line echoed to the server's log for the plugin: its `notifications/message`, or why
    /// one of its pushes was dropped. Its words are its own, so their rate is bounded too.
    Log,
    /// `background.begin` and `background.update` ([`crate::background`]); an end is never
    /// limited.
    Background,
}

/// The buckets of one plugin in one workspace, one per [`Push`].
#[derive(Debug, Default)]
pub struct PushRates {
    view_event: Bucket,
    status_changed: Bucket,
    links_changed: Bucket,
    log: Bucket,
    background: Bucket,
}

impl PushRates {
    /// Whether a push of `kind` at `now` is relayed, and what to log about it.
    pub fn take(&mut self, kind: Push, now: Instant) -> Verdict {
        match kind {
            Push::ViewEvent => &mut self.view_event,
            Push::StatusChanged => &mut self.status_changed,
            Push::LinksChanged => &mut self.links_changed,
            Push::Log => &mut self.log,
            Push::Background => &mut self.background,
        }
        .take(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_burst_goes_through_then_the_excess_is_dropped_and_counted() {
        let mut rates = PushRates::default();
        let now = Instant::now();
        for _ in 0..120 {
            assert_eq!(rates.take(Push::ViewEvent, now), Verdict::Relay);
        }
        assert_eq!(
            rates.take(Push::ViewEvent, now),
            Verdict::Drop { first: true }
        );
        assert_eq!(
            rates.take(Push::ViewEvent, now),
            Verdict::Drop { first: false }
        );
        // Another kind has its own bucket.
        assert_eq!(rates.take(Push::StatusChanged, now), Verdict::Relay);
        let later = now + Duration::from_millis(100);
        assert_eq!(
            rates.take(Push::ViewEvent, later),
            Verdict::RelayAfter { dropped: 2 }
        );
        assert_eq!(rates.take(Push::ViewEvent, later), Verdict::Relay);
    }

    /// A view sending 60 a second for a minute loses none.
    #[test]
    fn the_sustained_rate_is_never_dropped() {
        let mut rates = PushRates::default();
        let start = Instant::now();
        for i in 0..3600u64 {
            let now = start + Duration::from_micros(i * 1_000_000 / 60);
            assert_eq!(rates.take(Push::LinksChanged, now), Verdict::Relay, "{i}");
        }
    }

    /// A loop pushing as fast as it can gets the burst plus the refill, no more.
    #[test]
    fn a_loop_is_held_to_the_rate() {
        let mut rates = PushRates::default();
        let start = Instant::now();
        // One push every 10 µs for one second.
        let relayed = (0..100_000u64)
            .filter(|i| {
                let now = start + Duration::from_micros(i * 10);
                !matches!(rates.take(Push::ViewEvent, now), Verdict::Drop { .. })
            })
            .count();
        // The burst plus a second's refill.
        assert!((179..=181).contains(&relayed), "{relayed}");
    }
}
