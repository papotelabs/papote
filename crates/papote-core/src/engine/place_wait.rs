//! Showing that a conversation waits for a process slot (`claudeMaxProcesses`) rather than
//! thinks: [`Conversation::waiting_for_place_since`].
//!
//! The adapter says when a start waits and when the wait ends, on the request's
//! [`SlotWait`]; the engine, which polls the start, then publishes the header with the time
//! the wait began, and again without it. The time is kept **in memory** ([`PlaceWaits`]) and
//! put on what is published and on the snapshots only: it is never saved, so a restart leaves
//! none, and `updated_at` and the lists' order do not change with it. However the start ends
//! (the slot got, a failure, Stop, its future dropped), the wait is taken back.

use super::Engine;
use super::signal::{Flag, Pulse, Raced, race_pulse};
use crate::conversation::Conversation;
use crate::ids::ConversationId;
use crate::slot_wait::{SlotWait, SlotWaitSink};
use crate::time::Timestamp;
use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// The conversations waiting for a place: when the wait began, and how many of its starts
/// wait (a nested run's and its caller's are one conversation's).
pub(super) type PlaceWaits = Mutex<HashMap<ConversationId, (Timestamp, usize)>>;

/// What one start says of its wait, read by the loop that polls it.
#[derive(Default)]
pub(super) struct PlaceWait {
    waiting: AtomicBool,
    /// Bumped at each change, so the loop polling the start looks again.
    changed: Pulse,
}

impl PlaceWait {
    /// A wait to watch, and the handle its request carries.
    pub(super) fn new() -> (Arc<Self>, SlotWait) {
        let wait = Arc::new(Self::default());
        (wait.clone(), SlotWait::to(wait))
    }
}

impl SlotWaitSink for PlaceWait {
    fn began(&self) {
        self.waiting.store(true, Ordering::SeqCst);
        self.changed.bump();
    }

    fn ended(&self) {
        self.waiting.store(false, Ordering::SeqCst);
        self.changed.bump();
    }
}

/// One start's share of its conversation's wait, taken back when dropped.
struct Shown<'a> {
    engine: &'a Engine,
    conv: &'a Conversation,
    on: bool,
}

impl Shown<'_> {
    /// Counts this start among those waiting, or no longer, and publishes the header.
    fn set(&mut self, on: bool) {
        if on == self.on {
            return;
        }
        self.on = on;
        {
            let mut waits = self.engine.place_waits();
            if on {
                let now = self.engine.ports.clock.now();
                waits.entry(self.conv.id.clone()).or_insert((now, 0)).1 += 1;
            } else if let Some(wait) = waits.get_mut(&self.conv.id) {
                wait.1 = wait.1.saturating_sub(1);
                if wait.1 == 0 {
                    waits.remove(&self.conv.id);
                }
            }
        }
        self.engine.publish_conversation(self.conv);
    }
}

impl Drop for Shown<'_> {
    fn drop(&mut self) {
        self.set(false);
    }
}

impl Engine {
    fn place_waits(&self) -> MutexGuard<'_, HashMap<ConversationId, (Timestamp, usize)>> {
        // The map stays valid even if a holder panicked.
        self.place_waits.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// When conversation `id` began to wait for a place; `None` when it does not wait.
    pub(super) fn place_wait_of(&self, id: &ConversationId) -> Option<Timestamp> {
        self.place_waits().get(id).map(|(since, _)| *since)
    }

    /// `conv` as it is shown: with when its wait for a place began, while it waits.
    pub(super) fn with_place_wait(&self, mut conv: Conversation) -> Conversation {
        conv.waiting_for_place_since = self.place_wait_of(&conv.id);
        conv
    }

    /// Runs `start`, a start of `conv` that reports its wait for a slot to `wait`, until it
    /// finishes (`Some`) or `stop` is raised (`None`, and `start` is dropped). While the start
    /// says it waits, `conv` is published as waiting for a place; it no longer is when this
    /// returns or is dropped.
    pub(super) async fn watch_place<F: Future + Unpin>(
        &self,
        conv: &Conversation,
        wait: &PlaceWait,
        stop: &Flag,
        mut start: F,
    ) -> Option<F::Output> {
        let mut shown = Shown {
            engine: self,
            conv,
            on: false,
        };
        loop {
            // Counted before the state is read: a change after it ends the race below.
            let seen = wait.changed.count();
            shown.set(wait.waiting.load(Ordering::SeqCst));
            match race_pulse(stop, &wait.changed, seen, &mut start).await {
                Raced::Done(out) => return Some(out),
                Raced::Raised => return None,
                Raced::Pulsed => {}
            }
        }
    }
}
