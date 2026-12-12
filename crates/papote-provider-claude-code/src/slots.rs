//! The process slots (`claudeMaxProcesses`): at most `max` conversations with a `claude`
//! process at once, where `max` is read at each start (a setting that changes applies to the
//! next segment, without a restart).
//!
//! A slot is a **conversation's**, not a process's. A nested `call_agent` runs inside its
//! caller's conversation while the caller's `claude` waits on that call, its slot held; a
//! nested segment that waited for a slot of its own would wait forever at a limit of 1, or
//! once every slot is held by a caller (wiki: Agent protocol › Calling another agent). So a
//! segment of a conversation that already holds a slot shares it, and the slot is freed when
//! the last of them ends. Outside nested calls a conversation runs one `claude` at a time
//! (one turn, segments one after another, compaction only on the person's turn), so sharing
//! changes nothing there. A call tree is at most `MAX_DEPTH` + 1 processes on one slot, each
//! under its own memory cap.

use papote_core::ids::ConversationId;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::Notify;

/// The conversations holding a slot, each with the number of its segments on it.
#[derive(Default)]
pub(crate) struct Slots {
    held: Mutex<HashMap<ConversationId, usize>>,
    freed: Notify,
}

/// A conversation's share of its slot; dropping the last share frees the slot.
pub(crate) struct Slot {
    slots: Arc<Slots>,
    conversation: ConversationId,
}

impl Slots {
    fn held(&self) -> MutexGuard<'_, HashMap<ConversationId, usize>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A share of `conversation`'s slot: at once when one of its segments holds the slot (a
    /// nested run under its caller), else once fewer than `max` (at least 1) conversations
    /// hold one.
    pub async fn acquire(self: &Arc<Self>, conversation: &ConversationId, max: usize) -> Slot {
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
            freed.await;
        }
    }

    /// Takes a share of `conversation`'s slot if it holds one or one is free; false otherwise.
    fn take(&self, conversation: &ConversationId, max: usize) -> bool {
        let mut held = self.held();
        let taken = held.len();
        match held.entry(conversation.clone()) {
            Entry::Occupied(mut shares) => *shares.get_mut() += 1,
            Entry::Vacant(free) if taken < max.max(1) => {
                free.insert(1);
            }
            Entry::Vacant(_) => return false,
        }
        true
    }

    /// Slots held now.
    #[cfg(test)]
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
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::time::timeout;

    const SHORT: Duration = Duration::from_millis(100);

    fn conv(last: char) -> ConversationId {
        ConversationId::parse(&format!("c_01ARZ3NDEKTSV4RRFFQ69G5FA{last}")).expect("an id")
    }

    #[tokio::test]
    async fn a_start_past_the_limit_waits_for_a_slot() {
        let slots = Arc::new(Slots::default());
        let first = slots.acquire(&conv('1'), 1).await;
        assert!(timeout(SHORT, slots.acquire(&conv('2'), 1)).await.is_err());
        drop(first);
        let second = timeout(SHORT, slots.acquire(&conv('2'), 1))
            .await
            .expect("a slot is free");
        assert_eq!(slots.running(), 1);
        drop(second);
        assert_eq!(slots.running(), 0);
    }

    #[tokio::test]
    async fn a_conversation_holding_a_slot_shares_it_until_its_last_segment_ends() {
        let slots = Arc::new(Slots::default());
        let caller = slots.acquire(&conv('1'), 1).await;
        let nested = timeout(SHORT, slots.acquire(&conv('1'), 1))
            .await
            .expect("the caller's slot covers its nested run");
        assert_eq!(slots.running(), 1);
        drop(caller);
        assert!(
            timeout(SHORT, slots.acquire(&conv('2'), 1)).await.is_err(),
            "the nested segment still holds the slot"
        );
        drop(nested);
        assert_eq!(slots.running(), 0);
    }

    #[tokio::test]
    async fn a_raised_limit_lets_the_next_start_in() {
        let slots = Arc::new(Slots::default());
        let _first = slots.acquire(&conv('1'), 1).await;
        assert!(timeout(SHORT, slots.acquire(&conv('2'), 1)).await.is_err());
        let _second = timeout(SHORT, slots.acquire(&conv('2'), 2))
            .await
            .expect("the limit is 2 now");
        assert_eq!(slots.running(), 2);
    }

    #[tokio::test]
    async fn a_limit_of_zero_still_lets_one_run() {
        let slots = Arc::new(Slots::default());
        let _one = timeout(SHORT, slots.acquire(&conv('1'), 0))
            .await
            .expect("one always runs");
    }
}
