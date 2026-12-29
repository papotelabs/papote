//! The process slots (`claudeMaxProcesses`): at most `max` conversations with a CLI process at
//! once, or any number when there is no limit (`None`, the setting's 0 and its default).
//! `max` is read at each start: a setting that changes applies to the next segment, without a
//! restart. A start already waiting keeps the limit it was started with.
//!
//! A slot is a **conversation's**, not a process's. A nested `call_agent` runs inside its
//! caller's conversation while the caller's CLI waits on that call, its slot held; a nested
//! segment that waited for a slot of its own would wait forever at a limit of 1, or once every
//! slot is held by a caller (wiki: Agent protocol › Calling another agent). So a segment of a
//! conversation that already holds a slot shares it, and the slot is freed when the last of
//! them ends. Outside nested calls a conversation runs one CLI at a time (one turn, segments
//! one after another, compaction only on the person's turn), so sharing changes nothing there.
//! A call tree is at most `MAX_DEPTH` + 1 processes on one slot, each under its own memory cap.

use papote_core::ids::ConversationId;
use papote_core::slot_wait::SlotWait;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::Notify;

/// The conversations holding a slot, each with the number of its segments on it.
#[derive(Default)]
pub struct Slots {
    held: Mutex<HashMap<ConversationId, usize>>,
    freed: Notify,
}

/// A conversation's share of its slot; dropping the last share frees the slot.
pub struct Slot {
    slots: Arc<Slots>,
    conversation: ConversationId,
}

impl Slots {
    fn held(&self) -> MutexGuard<'_, HashMap<ConversationId, usize>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A share of `conversation`'s slot: at once when there is no limit (`max` is `None`) or
    /// one of its segments holds the slot (a nested run under its caller), else once fewer
    /// than `max` conversations hold one. A start that has to wait says so on `wait`, from
    /// then until it has the slot or is given up; one that gets its slot at once says nothing.
    pub async fn acquire(
        self: &Arc<Self>,
        conversation: &ConversationId,
        max: Option<NonZeroUsize>,
        wait: &SlotWait,
    ) -> Slot {
        // Kept while waiting; dropped with this future, or once the slot is taken.
        let mut waiting = None;
        loop {
            let freed = self.freed.notified();
            tokio::pin!(freed);
            freed.as_mut().enable();
            if self.take(conversation, max) {
                return Slot {
                    slots: self.clone(),
                    conversation: conversation.clone(),
                };
            }
            if waiting.is_none() {
                waiting = Some(wait.begin());
            }
            freed.await;
        }
    }

    /// Takes a share of `conversation`'s slot if it holds one or one is free; false otherwise.
    fn take(&self, conversation: &ConversationId, max: Option<NonZeroUsize>) -> bool {
        let mut held = self.held();
        let taken = held.len();
        match held.entry(conversation.clone()) {
            Entry::Occupied(mut shares) => *shares.get_mut() += 1,
            Entry::Vacant(free) if max.is_none_or(|max| taken < max.get()) => {
                free.insert(1);
            }
            Entry::Vacant(_) => return false,
        }
        true
    }

    /// Slots held now.
    pub fn running(&self) -> usize {
        self.held().len()
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut held = self.slots.held();
        if let Entry::Occupied(mut shares) = held.entry(self.conversation.clone()) {
            *shares.get_mut() = shares.get().saturating_sub(1);
            if *shares.get() == 0 {
                shares.remove();
            }
        }
        drop(held);
        self.slots.freed.notify_waiters();
    }
}

#[cfg(test)]
#[path = "slots_tests.rs"]
mod tests;
