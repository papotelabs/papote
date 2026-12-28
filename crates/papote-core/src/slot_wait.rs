//! A start that waits for a process slot (`claudeMaxProcesses`), told to whoever asked for it:
//! the engine then shows the conversation waiting for a place rather than thinking
//! ([`crate::conversation::Conversation::waiting_for_place_since`]).
//!
//! A request carries a [`SlotWait`] ([`crate::outside::SegmentRequest::slot_wait`],
//! [`crate::outside::CompactRequest::slot_wait`]). An adapter that makes a start wait for a
//! slot calls [`SlotWait::begin`] when it really waits (never for a slot got at once) and keeps
//! the answer until it has the slot: dropping it says the wait ended, so a start given up (its
//! future dropped) says so too. An adapter with no slots ignores it.

use std::sync::Arc;

/// Told when a start begins to wait for a process slot and when that wait ends.
pub trait SlotWaitSink: Send + Sync {
    /// The start waits: no slot was free.
    fn began(&self);
    /// The wait ended: the slot was got, or the start was given up.
    fn ended(&self);
}

/// Where an adapter says that a start waits for a slot; by default it tells no one.
#[derive(Clone, Default)]
pub struct SlotWait(Option<Arc<dyn SlotWaitSink>>);

impl SlotWait {
    /// A handle telling `sink`.
    pub fn to(sink: Arc<dyn SlotWaitSink>) -> Self {
        Self(Some(sink))
    }

    /// Says the start waits. The wait lasts as long as the answer is kept: dropping it says
    /// the wait ended.
    #[must_use = "dropping it says the wait ended"]
    pub fn begin(&self) -> SlotWaiting {
        if let Some(sink) = &self.0 {
            sink.began();
        }
        SlotWaiting(self.0.clone())
    }
}

/// A wait for a slot going on ([`SlotWait::begin`]); dropped when it ends.
pub struct SlotWaiting(Option<Arc<dyn SlotWaitSink>>);

impl Drop for SlotWaiting {
    fn drop(&mut self) {
        if let Some(sink) = &self.0 {
            sink.ended();
        }
    }
}

/// Two requests are the same request whoever is told of their wait.
impl PartialEq for SlotWait {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for SlotWait {}

impl std::fmt::Debug for SlotWait {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() {
            "SlotWait(told)"
        } else {
            "SlotWait(none)"
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct Counted {
        began: AtomicUsize,
        ended: AtomicUsize,
    }

    impl SlotWaitSink for Counted {
        fn began(&self) {
            self.began.fetch_add(1, Ordering::SeqCst);
        }
        fn ended(&self) {
            self.ended.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn a_wait_is_told_when_it_begins_and_when_its_answer_is_dropped() {
        let sink = Arc::new(Counted::default());
        let wait = SlotWait::to(sink.clone());
        let counts = || {
            (
                sink.began.load(Ordering::SeqCst),
                sink.ended.load(Ordering::SeqCst),
            )
        };
        assert_eq!(counts(), (0, 0));
        let waiting = wait.clone().begin();
        assert_eq!(counts(), (1, 0));
        drop(waiting);
        assert_eq!(counts(), (1, 1));
        // The default tells no one, and equals any other: a request is the same either way.
        drop(SlotWait::default().begin());
        assert_eq!(counts(), (1, 1));
        assert_eq!(wait, SlotWait::default());
        assert_eq!(format!("{wait:?}"), "SlotWait(told)");
    }
}
