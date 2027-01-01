//! What [`super::child_notice`] remembers, in memory: the `papote.wait_conversation` and
//! `papote.send_message` waits in progress, the state last told for each child, how many
//! times a child's notices woke a parent, the closes, stops and deletions a parent made of its
//! own child (its own acts, never told to it), and the quiet notices queued in a parent.

use crate::conversation::{Conversation, ConversationState, Turn, TurnStatus};
use crate::ids::{ConversationId, MessageId, RunId};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// A child's change of state to tell its parent: `quiet` when it must not wake the parent
/// (someone else closed the child): it is queued in the parent, read with its next message.
#[derive(Debug, Clone)]
pub(super) struct ChildChange {
    pub conv: Conversation,
    pub quiet: bool,
}

/// A stop the direct parent made of its child's turn, whose turn a save settles: covered (not
/// told) when that turn was saved stopped.
#[derive(Debug, Clone)]
pub(super) struct SettledStop {
    pub child: ConversationId,
    pub turn: RunId,
    pub stopped: bool,
}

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
    held: Option<ChildChange>,
}

#[derive(Debug, Default)]
struct Inner {
    waits: HashMap<Pair, Wait>,
    told: HashMap<ConversationId, ConversationState>,
    by_child: HashMap<ConversationId, u32>,
    by_pool: HashMap<RunId, u32>,
    /// Children their direct parent is closing, while its close is being saved.
    own_closes: HashSet<ConversationId>,
    /// The turn of each child its direct parent stopped, until that turn settles.
    own_stops: HashMap<ConversationId, RunId>,
    /// Children their direct parent deleted, until purged or restored.
    own_deletes: HashSet<ConversationId>,
    /// Quiet notices queued (by id), with the parent they wait in, until read or removed.
    quiet: HashMap<MessageId, ConversationId>,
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

    /// Holds back the notice of a child's change when `parent` waits on it; whether it does.
    pub(super) fn hold_if_waiting(&self, parent: &ConversationId, change: &ChildChange) -> bool {
        match self
            .inner()
            .waits
            .get_mut(&(parent.clone(), change.conv.id.clone()))
        {
            Some(wait) => {
                wait.held = Some(change.clone());
                true
            }
            None => false,
        }
    }

    /// Drops what a wait of `parent` on `child` held back: a later change, the parent's own
    /// act, supersedes it, and is not told.
    fn clear_held(&self, parent: &ConversationId, child: &ConversationId) {
        if let Some(wait) = self.inner().waits.get_mut(&(parent.clone(), child.clone())) {
            wait.held = None;
        }
    }

    /// Notes that `child`'s direct parent is closing it, until the guard is dropped: the save
    /// of that close (from `your-turn` or `done`) tells the parent nothing.
    pub(super) fn closing_own(&self, child: &ConversationId) -> OwnClose<'_> {
        self.inner().own_closes.insert(child.clone());
        OwnClose {
            notes: self,
            child: child.clone(),
        }
    }

    /// Whether `child`'s direct parent is closing it ([`ChildNotes::closing_own`]).
    pub(super) fn is_own_close(&self, child: &ConversationId) -> bool {
        self.inner().own_closes.contains(child)
    }

    /// Notes that `child`'s direct parent stopped its turn `turn`: the save that ends that
    /// turn stopped tells the parent nothing. Replaces an older note of the child.
    pub(super) fn note_own_stop(&self, child: &ConversationId, turn: &RunId) {
        self.inner().own_stops.insert(child.clone(), turn.clone());
    }

    /// Takes back [`ChildNotes::note_own_stop`] of `child`'s turn `turn`, if it is still there.
    pub(super) fn drop_own_stop(&self, child: &ConversationId, turn: &RunId) {
        let mut inner = self.inner();
        if inner.own_stops.get(child) == Some(turn) {
            inner.own_stops.remove(child);
        }
    }

    /// The noted stops whose turn `turns` settle (completed, stopped, failed: no longer
    /// running nor waiting).
    pub(super) fn settled_stops(&self, turns: &[Turn]) -> Vec<SettledStop> {
        let inner = self.inner();
        turns
            .iter()
            .filter(|t| !matches!(t.status, TurnStatus::Running | TurnStatus::Waiting))
            .filter(|t| inner.own_stops.get(&t.conversation_id) == Some(&t.id))
            .map(|t| SettledStop {
                child: t.conversation_id.clone(),
                turn: t.id.clone(),
                stopped: t.status == TurnStatus::Stopped,
            })
            .collect()
    }

    /// A save is done: the stops it settled are forgotten, a wait that held an older change
    /// of a child whose own act it saved holds nothing, and the queued messages it removed
    /// (read or taken back) are no quiet notices any more.
    pub(super) fn saved(
        &self,
        stops: &[SettledStop],
        own: &[(ConversationId, ConversationId)],
        removed: &[MessageId],
    ) {
        for stop in stops {
            self.drop_own_stop(&stop.child, &stop.turn);
        }
        for (parent, child) in own {
            self.clear_held(parent, child);
        }
        let mut inner = self.inner();
        for id in removed {
            inner.quiet.remove(id);
        }
    }

    /// Notes (`true`) or forgets that `child`'s direct parent deleted it: its purge queues
    /// the parent no notice.
    pub(super) fn own_delete(&self, child: &ConversationId, deleted: bool) {
        let mut inner = self.inner();
        if deleted {
            inner.own_deletes.insert(child.clone());
        } else {
            inner.own_deletes.remove(child);
        }
    }

    /// Whether `child`'s direct parent deleted it ([`ChildNotes::own_delete`]).
    pub(super) fn is_own_delete(&self, child: &ConversationId) -> bool {
        self.inner().own_deletes.contains(child)
    }

    /// Notes (`true`) or forgets that the message `id`, queued in `parent`, is a quiet notice:
    /// it alone starts no turn ([`super::Engine::continue_with_queued`]).
    pub(super) fn quiet(&self, parent: &ConversationId, id: &MessageId, quiet: bool) {
        let mut inner = self.inner();
        if quiet {
            inner.quiet.insert(id.clone(), parent.clone());
        } else {
            inner.quiet.remove(id);
        }
    }

    /// Whether the queued message `id` is a quiet notice.
    pub(super) fn is_quiet(&self, id: &MessageId) -> bool {
        self.inner().quiet.contains_key(id)
    }

    /// `child` left `ended` (reopened): a close after it is news again.
    pub(super) fn left_ended(&self, child: &ConversationId) {
        let mut inner = self.inner();
        if inner.told.get(child) == Some(&ConversationState::Ended) {
            inner.told.remove(child);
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
        inner.own_closes.remove(id);
        inner.own_stops.remove(id);
        inner.own_deletes.remove(id);
        inner.quiet.retain(|_, parent| parent != id);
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
    fn release(&self, key: &Pair) -> Option<ChildChange> {
        let mut inner = self.inner();
        let wait = inner.waits.get_mut(key)?;
        wait.count -= 1;
        if wait.count > 0 {
            return None;
        }
        let wait = inner.waits.remove(key)?;
        wait.held
            .filter(|held| Some(held.conv.state) != wait.reported)
    }
}

/// A close of a child by its direct parent, noted until dropped ([`ChildNotes::closing_own`]).
pub(super) struct OwnClose<'a> {
    notes: &'a ChildNotes,
    child: ConversationId,
}

impl Drop for OwnClose<'_> {
    /// The close was saved (and its save read the note) or failed: either way it is over.
    fn drop(&mut self) {
        self.notes.inner().own_closes.remove(&self.child);
    }
}

impl WaitGuard<'_> {
    /// Ends the wait: the change saved meanwhile that its answer did not report, if any (it
    /// must be told now).
    pub(super) fn finish(mut self) -> Option<ChildChange> {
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
