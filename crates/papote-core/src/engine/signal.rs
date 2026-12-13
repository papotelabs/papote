//! What lets the person stop a turn the loop is running: a one-way flag futures can wait on,
//! and a race of a future against it. Plain std: the core has no runtime and does no IO.

use crate::choice::Choice;
use crate::ids::{MessageId, RunId};
use std::collections::HashSet;
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

/// Raised once, never lowered. Every future waiting on it is woken when it is raised.
#[derive(Debug, Default)]
pub(super) struct Flag {
    raised: AtomicBool,
    wakers: Mutex<Vec<Waker>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // The list of wakers stays valid even if a holder panicked.
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Flag {
    /// Raises the flag and wakes its waiters. `true` when this call raised it, `false` when it
    /// was raised already.
    pub fn raise(&self) -> bool {
        let was = self.raised.swap(true, Ordering::SeqCst);
        let wakers = std::mem::take(&mut *lock(&self.wakers));
        for waker in wakers {
            waker.wake();
        }
        !was
    }

    /// Whether it was raised.
    pub fn is_raised(&self) -> bool {
        self.raised.load(Ordering::SeqCst)
    }

    /// Ready once raised; otherwise registers the task to be woken by [`Flag::raise`].
    fn poll_raised(&self, cx: &mut Context<'_>) -> Poll<()> {
        if self.is_raised() {
            return Poll::Ready(());
        }
        {
            let mut wakers = lock(&self.wakers);
            if !wakers.iter().any(|w| w.will_wake(cx.waker())) {
                wakers.push(cx.waker().clone());
            }
        }
        // Raised between the first check and the registration: do not miss it.
        if self.is_raised() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }

    /// Waits until the flag is raised.
    pub async fn wait(&self) {
        poll_fn(|cx| self.poll_raised(cx)).await;
    }
}

/// Runs `fut` until it finishes (`Some`) or `flag` is raised (`None`, and `fut` is dropped:
/// a provider request in flight is cancelled by dropping it).
pub(super) async fn race<F: Future>(flag: &Flag, fut: F) -> Option<F::Output> {
    let mut fut = pin!(fut);
    poll_fn(|cx| {
        if flag.poll_raised(cx).is_ready() {
            return Poll::Ready(None);
        }
        fut.as_mut().poll(cx).map(Some)
    })
    .await
}

/// A count that only grows, futures waiting for it to pass a value they saw: told each time
/// the person queues a message while the loop runs.
#[derive(Debug, Default)]
pub(super) struct Pulse {
    count: AtomicU64,
    wakers: Mutex<Vec<Waker>>,
}

impl Pulse {
    /// Adds one and wakes the waiters.
    pub fn bump(&self) {
        self.count.fetch_add(1, Ordering::SeqCst);
        let wakers = std::mem::take(&mut *lock(&self.wakers));
        for waker in wakers {
            waker.wake();
        }
    }

    /// The count now.
    pub fn count(&self) -> u64 {
        self.count.load(Ordering::SeqCst)
    }

    /// Ready once the count is past `seen`; otherwise registers the task to be woken.
    fn poll_past(&self, seen: u64, cx: &mut Context<'_>) -> Poll<()> {
        if self.count() > seen {
            return Poll::Ready(());
        }
        {
            let mut wakers = lock(&self.wakers);
            if !wakers.iter().any(|w| w.will_wake(cx.waker())) {
                wakers.push(cx.waker().clone());
            }
        }
        // Bumped between the first check and the registration: do not miss it.
        if self.count() > seen {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}

/// How [`race_pulse`] ended.
pub(super) enum Raced<T> {
    /// The future finished.
    Done(T),
    /// The flag was raised.
    Raised,
    /// The pulse passed the count seen.
    Pulsed,
}

/// Polls `fut` until it finishes, `flag` is raised or `pulse` passes `seen`. Unlike [`race`],
/// `fut` is borrowed, not dropped, when the pulse wins: it is polled again later, so nothing it
/// had read is lost.
pub(super) async fn race_pulse<F: Future + Unpin>(
    flag: &Flag,
    pulse: &Pulse,
    seen: u64,
    fut: &mut F,
) -> Raced<F::Output> {
    poll_fn(|cx| {
        if flag.poll_raised(cx).is_ready() {
            return Poll::Ready(Raced::Raised);
        }
        // Before `fut`: a stream that always has an event ready must not delay the pulse.
        if pulse.poll_past(seen, cx).is_ready() {
            return Poll::Ready(Raced::Pulsed);
        }
        std::pin::Pin::new(&mut *fut).poll(cx).map(Raced::Done)
    })
    .await
}

/// What became of the person's queued messages, so that each is read, handed to an outside
/// agent or taken back (`conversation.unqueue`), never two of these, whichever loop or action
/// reaches it. Kept by the engine, not by a run: a cancel and the next turn's start may cross.
/// In memory; ids are never reused, so a mark is never wrong, only kept.
#[derive(Debug, Default)]
pub(super) struct QueueDesk(Mutex<QueueMarks>);

#[derive(Debug, Default)]
struct QueueMarks {
    /// Read, or being read.
    taken: HashSet<MessageId>,
    /// Handed to an outside agent's running segment, not yet read by it.
    handed: HashSet<MessageId>,
    /// Taken back by the person, or being taken back.
    withdrawn: HashSet<MessageId>,
}

/// Why a queued message cannot be taken back.
pub(super) enum Untakeable {
    /// The model read it, or is reading it.
    Read,
    /// An outside agent's segment holds it.
    Handed,
}

impl QueueDesk {
    /// Marks each of `ids` taken to be read, but those taken back or already taken: returns
    /// those marked, in order. A handed one may be taken: its agent read it.
    pub fn take(&self, ids: Vec<MessageId>) -> Vec<MessageId> {
        let mut marks = lock(&self.0);
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if marks.withdrawn.contains(&id) || !marks.taken.insert(id.clone()) {
                continue;
            }
            marks.handed.remove(&id);
            out.push(id);
        }
        out
    }

    /// Takes back [`QueueDesk::take`] of `ids`: their reading was not saved, they wait again.
    pub fn untake(&self, ids: &[MessageId]) {
        let mut marks = lock(&self.0);
        for id in ids {
            marks.taken.remove(id);
        }
    }

    /// Marks `id` handed to an outside agent, unless it was taken back, read or handed
    /// already: whether it was marked now.
    pub fn hand(&self, id: &MessageId) -> bool {
        let mut marks = lock(&self.0);
        if marks.withdrawn.contains(id) || marks.taken.contains(id) {
            return false;
        }
        marks.handed.insert(id.clone())
    }

    /// The segment that held `id` ended without reading it: it can be taken back again.
    pub fn unhand(&self, id: &MessageId) {
        lock(&self.0).handed.remove(id);
    }

    /// Marks `id` taken back by the person, unless it was read or handed over meanwhile.
    pub fn withdraw(&self, id: &MessageId) -> Result<(), Untakeable> {
        let mut marks = lock(&self.0);
        if marks.taken.contains(id) {
            return Err(Untakeable::Read);
        }
        if marks.handed.contains(id) {
            return Err(Untakeable::Handed);
        }
        marks.withdrawn.insert(id.clone());
        Ok(())
    }

    /// Takes back [`QueueDesk::withdraw`]: the removal was not saved, the message waits again.
    pub fn unwithdraw(&self, id: &MessageId) {
        lock(&self.0).withdrawn.remove(id);
    }
}

/// The signals between [`super::Engine::drive`] running a turn and [`super::Engine::stop`].
#[derive(Debug)]
pub(super) struct RunSignals {
    /// The turn being driven.
    pub run: RunId,
    /// Raised by `stop`: the loop ends the turn at its next await.
    pub stop: Flag,
    /// Raised before [`RunSignals::stop`] when the server stops ([`super::Engine::shutdown`]):
    /// the loop then leaves the turn running, for [`super::Engine::recover`] to mark
    /// interrupted (resumable), rather than ending it as stopped by the person.
    pub interrupt: Flag,
    /// Raised when the loop let go of the conversation, so `stop` can finish the job.
    pub ended: Flag,
    /// Bumped each time the person queues a message while the loop runs: an outside agent's
    /// segment hands it over at once ([`super::Engine::send_with`]).
    pub queued: Pulse,
    /// The PAME changes made while the loop runs (`conversation.choose`).
    choice: Mutex<ChoiceSlot>,
    /// The title a model wrote for the conversation while the loop runs
    /// ([`super::auto_title`]).
    title: Mutex<TitleSlot>,
    /// The tag changes plugins made while the loop runs ([`super::plugin_tags`]).
    tags: Mutex<TagSlot>,
    /// The changes the person made to the conversation's tools while the loop runs
    /// ([`super::conversation_tools`]).
    tools: Mutex<ToolSlot>,
}

/// The person's changes of the conversation's tools while the loop runs, in order, not yet in
/// the loop's record. Read by the loop's next tool list and call check
/// ([`RunSignals::pending_tools`]), taken by its next save; closed once the loop is done saving.
#[derive(Debug, Default)]
struct ToolSlot {
    closed: bool,
    pending: Vec<crate::conversation_tools::ToolChange>,
}

/// What plugins changed of the conversation's tags while the loop runs, in order, not yet put
/// in the loop's record. Taken by the loop's next save ([`RunSignals::take_tags`]); closed once
/// the loop is done saving.
#[derive(Debug, Default)]
struct TagSlot {
    closed: bool,
    pending: Vec<crate::plugin::conversation_tags::TagOp>,
}

/// A title written for a conversation whose title is still `placeholder`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TitleOffer {
    /// The title the first message gave: the offer stands only while the conversation has it.
    pub placeholder: String,
    /// The title to give instead.
    pub title: String,
}

/// What the auto title handed the loop. The offer is kept (not taken) by each save of the
/// loop, as a PAME change is: a nested run and its caller both carry it. The cost is taken
/// once, by the save that counts it.
#[derive(Debug, Default)]
struct TitleSlot {
    closed: bool,
    offer: Option<TitleOffer>,
    cost_micros: u64,
}

/// The latest PAME change made while the loop runs. Kept (not taken) by each save of the
/// loop, so a later change builds on it; closed once the loop is done saving.
#[derive(Debug, Default)]
struct ChoiceSlot {
    closed: bool,
    latest: Option<Choice>,
}

impl RunSignals {
    pub fn new(run: RunId) -> Self {
        Self {
            run,
            stop: Flag::default(),
            interrupt: Flag::default(),
            ended: Flag::default(),
            queued: Pulse::default(),
            choice: Mutex::default(),
            title: Mutex::default(),
            tags: Mutex::default(),
            tools: Mutex::default(),
        }
    }

    /// Hands the loop the person's `changes` of the conversation's tools. `false` once the loop
    /// is done saving: the caller waits for it to let go and saves on its own.
    pub fn change_tools(&self, changes: Vec<crate::conversation_tools::ToolChange>) -> bool {
        let mut slot = lock(&self.tools);
        if slot.closed {
            return false;
        }
        slot.pending.extend(changes);
        true
    }

    /// The changes pending, left in place: a step reads them before its save takes them.
    pub fn pending_tools(&self) -> Vec<crate::conversation_tools::ToolChange> {
        lock(&self.tools).pending.clone()
    }

    /// The changes pending, which this call takes.
    pub fn take_tools(&self) -> Vec<crate::conversation_tools::ToolChange> {
        std::mem::take(&mut lock(&self.tools).pending)
    }

    /// Closes the slot and returns what [`RunSignals::take_tools`] would, for the loop's last
    /// save.
    pub fn close_tools(&self) -> Vec<crate::conversation_tools::ToolChange> {
        lock(&self.tools).closed = true;
        self.take_tools()
    }

    /// Runs `change` on the tag changes pending for the loop, under the slot's lock, so two
    /// requests at once are judged one after the other. `None` once the loop is done saving:
    /// the caller waits for it to let go and saves on its own.
    pub fn change_tags<R>(
        &self,
        change: impl FnOnce(&mut Vec<crate::plugin::conversation_tags::TagOp>) -> R,
    ) -> Option<R> {
        let mut slot = lock(&self.tags);
        (!slot.closed).then(|| change(&mut slot.pending))
    }

    /// The tag changes pending, which this call takes.
    pub fn take_tags(&self) -> Vec<crate::plugin::conversation_tags::TagOp> {
        std::mem::take(&mut lock(&self.tags).pending)
    }

    /// Closes the slot and returns what [`RunSignals::take_tags`] would, for the loop's last
    /// save.
    pub fn close_tags(&self) -> Vec<crate::plugin::conversation_tags::TagOp> {
        lock(&self.tags).closed = true;
        self.take_tags()
    }

    /// Hands the loop a title for its conversation (`None`: the call gave none) and what the
    /// call cost, for its next save. `false` once the loop is done saving: the caller waits
    /// for it to let go and saves on its own.
    pub fn offer_title(&self, offer: Option<TitleOffer>, cost_micros: u64) -> bool {
        let mut slot = lock(&self.title);
        if slot.closed {
            return false;
        }
        if offer.is_some() {
            slot.offer = offer;
        }
        slot.cost_micros = slot.cost_micros.saturating_add(cost_micros);
        true
    }

    /// The title offered while the loop runs, if any, and the cost not counted yet, which
    /// this call takes.
    pub fn take_title(&self) -> (Option<TitleOffer>, u64) {
        let mut slot = lock(&self.title);
        (slot.offer.clone(), std::mem::take(&mut slot.cost_micros))
    }

    /// Closes the slot and returns what [`RunSignals::take_title`] would, for the loop's last
    /// save.
    pub fn close_title(&self) -> (Option<TitleOffer>, u64) {
        lock(&self.title).closed = true;
        self.take_title()
    }

    /// The latest change made while the loop runs, if any.
    pub fn latest_choice(&self) -> Option<Choice> {
        lock(&self.choice).latest.clone()
    }

    /// Runs `change` on the latest change (`None`: none yet) under the slot's lock and keeps
    /// its result. `None` once the loop is done saving: the caller retries on its own.
    pub fn change_choice<E>(
        &self,
        change: impl FnOnce(Option<&Choice>) -> Result<Choice, E>,
    ) -> Option<Result<Choice, E>> {
        let mut slot = lock(&self.choice);
        if slot.closed {
            return None;
        }
        let next = change(slot.latest.as_ref());
        if let Ok(choice) = &next {
            slot.latest = Some(choice.clone());
        }
        Some(next)
    }

    /// Closes the slot and returns the latest change, for the loop's last save.
    pub fn close_choice(&self) -> Option<Choice> {
        let mut slot = lock(&self.choice);
        slot.closed = true;
        slot.latest.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::block_on;

    #[test]
    fn race_returns_none_when_the_flag_is_raised_first() {
        let flag = Flag::default();
        flag.raise();
        assert_eq!(block_on(race(&flag, async { 1 })), None);
        let open = Flag::default();
        assert_eq!(block_on(race(&open, async { 1 })), Some(1));
        block_on(flag.wait());
    }

    #[test]
    fn a_pulse_past_the_count_seen_wins_and_leaves_the_future_to_poll_again() {
        let (stop, pulse) = (Flag::default(), Pulse::default());
        let mut ready = std::future::ready(7);
        let seen = pulse.count();
        assert!(matches!(
            block_on(race_pulse(&stop, &pulse, seen, &mut ready)),
            Raced::Done(7)
        ));
        pulse.bump();
        let mut pending = std::future::pending::<()>();
        assert!(matches!(
            block_on(race_pulse(&stop, &pulse, seen, &mut pending)),
            Raced::Pulsed
        ));
        // Seen now: only the stop ends the wait on a future that never finishes.
        stop.raise();
        assert!(matches!(
            block_on(race_pulse(&stop, &pulse, pulse.count(), &mut pending)),
            Raced::Raised
        ));
    }
}
