//! What [`super::child_notice`] remembers, in memory: the `papote.wait_conversation` and
//! `papote.send_message` waits in progress, the state last told for each child, and how many
//! times a child's notices woke a parent.

use crate::conversation::{Conversation, ConversationState};
use crate::ids::{ConversationId, RunId};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Most turns of parents that the notices of one child start: past it they are queued only.
pub(super) const WAKES_PER_CHILD: u32 = 25;
/// Most turns of parents that the notices of the conversations of one budget pool start.
pub(super) const WAKES_PER_POOL: u32 = 100;

type Pair = (ConversationId, ConversationId);

/// A wait of a parent on a child: how many are in progress, the state the last one reported
/// as its answer, and the newest change saved meanwhile, whose notice is held back.
#[derive(Debug, Default)]
struct Wait {
    count: usize,
    reported: Option<ConversationState>,
    held: Option<Conversation>,
}

#[derive(Debug, Default)]
struct Inner {
    waits: HashMap<Pair, Wait>,
    told: HashMap<ConversationId, ConversationState>,
    by_child: HashMap<ConversationId, u32>,
    by_pool: HashMap<RunId, u32>,
}

/// The notes of the notices of started conversations.
#[derive(Debug, Default)]
pub(super) struct ChildNotes(Mutex<Inner>);

/// A wait on a child, registered until it is finished ([`WaitGuard::finish`]) or dropped.
pub(super) struct WaitGuard<'a> {
    notes: &'a ChildNotes,
    key: Pair,
    released: bool,
}

impl ChildNotes {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Registers a wait of `parent` on `child`: a change of the child saved while it lasts is
    /// the wait's to report, and told after it only when the wait did not report it.
    pub(super) fn begin_wait(
        &self,
        parent: &ConversationId,
        child: &ConversationId,
    ) -> WaitGuard<'_> {
        let key = (parent.clone(), child.clone());
        self.inner().waits.entry(key.clone()).or_default().count += 1;
        WaitGuard {
            notes: self,
            key,
            released: false,
        }
    }

    /// Notes that a wait of `parent` on `child` answered with `state`.
    pub(super) fn report(
        &self,
        parent: &ConversationId,
        child: &ConversationId,
        state: ConversationState,
    ) {
        if let Some(wait) = self.inner().waits.get_mut(&(parent.clone(), child.clone())) {
            wait.reported = Some(state);
        }
    }

    /// Holds back the notice of `child`'s change when `parent` waits on it; whether it does.
    pub(super) fn hold_if_waiting(&self, parent: &ConversationId, child: &Conversation) -> bool {
        match self
            .inner()
            .waits
            .get_mut(&(parent.clone(), child.id.clone()))
        {
            Some(wait) => {
                wait.held = Some(child.clone());
                true
            }
            None => false,
        }
    }

    /// Notes that `conv`'s state is told, or is about to be; `false` when it was already: two
    /// saves of the same change tell once.
    pub(super) fn tell(&self, conv: &Conversation) -> bool {
        self.inner().told.insert(conv.id.clone(), conv.state) != Some(conv.state)
    }

    /// Notes that `child` works again: its next state is news.
    pub(super) fn saw_working(&self, child: &ConversationId) {
        self.inner().told.remove(child);
    }

    /// Takes back [`ChildNotes::tell`] of each of `convs`: the save failed.
    pub(super) fn untell(&self, convs: &[Conversation]) {
        self.forget_told(convs);
    }

    /// Forgets the state last told of each of `convs`.
    pub(super) fn forget_told(&self, convs: &[Conversation]) {
        let mut inner = self.inner();
        for conv in convs {
            inner.told.remove(&conv.id);
        }
    }

    /// Forgets what is noted of the purged conversation `id`.
    pub(super) fn forget(&self, id: &ConversationId) {
        let mut inner = self.inner();
        inner.told.remove(id);
        inner.by_child.remove(id);
        inner
            .waits
            .retain(|(parent, child), _| parent != id && child != id);
    }

    /// Whether the notices of `child` (of the pool led by `root`, if any) started as many turns
    /// as they may.
    pub(super) fn wakes_spent(&self, child: &ConversationId, root: Option<&RunId>) -> bool {
        let inner = self.inner();
        inner.by_child.get(child).copied().unwrap_or(0) >= WAKES_PER_CHILD
            || root.is_some_and(|r| inner.by_pool.get(r).copied().unwrap_or(0) >= WAKES_PER_POOL)
    }

    /// Counts a turn a notice of `child` started.
    pub(super) fn note_wake(&self, child: &ConversationId, root: Option<&RunId>) {
        let mut inner = self.inner();
        *inner.by_child.entry(child.clone()).or_default() += 1;
        if let Some(root) = root {
            *inner.by_pool.entry(root.clone()).or_default() += 1;
        }
    }

    /// Makes the wait end, either way, and takes what it held back.
    fn release(&self, key: &Pair) -> Option<Conversation> {
        let mut inner = self.inner();
        let wait = inner.waits.get_mut(key)?;
        wait.count -= 1;
        if wait.count > 0 {
            return None;
        }
        let wait = inner.waits.remove(key)?;
        wait.held.filter(|held| Some(held.state) != wait.reported)
    }
}

impl WaitGuard<'_> {
    /// Ends the wait: the change saved meanwhile that its answer did not report, if any (it
    /// must be told now).
    pub(super) fn finish(mut self) -> Option<Conversation> {
        self.released = true;
        self.notes.release(&self.key)
    }
}

impl Drop for WaitGuard<'_> {
    /// A wait dropped unfinished (its turn was cancelled) holds nothing back any more.
    fn drop(&mut self) {
        if !self.released {
            self.notes.release(&self.key);
        }
    }
}
