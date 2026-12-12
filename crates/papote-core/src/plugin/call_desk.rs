//! Where a question a plugin asks during one of its tool calls waits for the turn that made the
//! call: the same meeting point as [`super::grant_desk`], for any kind of question `Q` and
//! answer `A` (today a plugin's own `confirm.ask`, [`super::confirm_ask`]).
//!
//! - The engine opens a [`CallPump`] around each plugin tool call of a conversation and polls
//!   [`CallPump::next`] beside the call.
//! - The host, answering a request the plugin makes while serving that call, calls
//!   [`CallDesk::ask`]: the question reaches the pump of that conversation and plugin, and the
//!   host awaits the [`Asked`] future. With no pump open nobody can be asked, and `ask` says so
//!   at once.
//! - A question the engine took and dropped unanswered, or one left when the last pump of its
//!   pair closes (the call ended, a Stop dropped it), is answered [`DeskAnswer::abandoned`].
//!
//! The engine never spawns: the desk keeps wakers and answers only, and needs no runtime.

use super::names::PluginId;
use crate::ids::ConversationId;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

/// A question a plugin asks during a tool call: whose call it is.
pub trait DeskQuestion {
    /// The conversation whose tool call the plugin serves.
    fn conversation(&self) -> &ConversationId;
    /// The plugin asking.
    fn plugin(&self) -> &PluginId;
}

/// An answer to a [`DeskQuestion`], with the one given when nobody answers.
pub trait DeskAnswer {
    /// The answer of a question let go unanswered: its call ended or was stopped.
    fn abandoned() -> Self;
}

/// Why [`CallDesk::ask`] did not ask.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("no tool call of {plugin} for that conversation is under way, so nobody can be asked")]
pub struct NoCallOpen {
    plugin: PluginId,
}

/// The questions waiting for an answer, and the pumps that serve them.
pub struct CallDesk<Q, A> {
    state: Mutex<State<Q, A>>,
}

impl<Q, A> Default for CallDesk<Q, A> {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                next: 0,
                pumps: Vec::new(),
                waiting: VecDeque::new(),
            }),
        }
    }
}

struct State<Q, A> {
    next: u64,
    pumps: Vec<PumpEntry>,
    waiting: VecDeque<Waiting<Q, A>>,
}

struct PumpEntry {
    key: u64,
    conversation: ConversationId,
    plugin: PluginId,
    waker: Option<Waker>,
}

struct Waiting<Q, A> {
    key: u64,
    /// The question's conversation and plugin, kept apart so a closing pump (whose `Drop`
    /// cannot ask `Q`) finds its own.
    conversation: ConversationId,
    plugin: PluginId,
    question: Q,
    slot: Arc<Slot<A>>,
}

/// Where an answer is left for the host.
struct Slot<A>(Mutex<SlotState<A>>);

struct SlotState<A> {
    answer: Option<A>,
    waker: Option<Waker>,
    /// The engine let the question go without answering it.
    abandoned: bool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl<A> Slot<A> {
    fn new() -> Self {
        Self(Mutex::new(SlotState {
            answer: None,
            waker: None,
            abandoned: false,
        }))
    }

    /// Leaves `answer`, or, with `None`, marks the question abandoned; wakes the host.
    fn settle(&self, answer: Option<A>) {
        let waker = {
            let mut state = lock(&self.0);
            match answer {
                Some(answer) => state.answer = Some(answer),
                None => state.abandoned = true,
            }
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl<Q: DeskQuestion, A> CallDesk<Q, A> {
    /// Opens a pump for a tool call of `plugin` made by a turn of `conversation`, closed when
    /// dropped.
    pub fn pump(&self, conversation: &ConversationId, plugin: &PluginId) -> CallPump<'_, Q, A> {
        let mut state = lock(&self.state);
        state.next += 1;
        let key = state.next;
        state.pumps.push(PumpEntry {
            key,
            conversation: conversation.clone(),
            plugin: plugin.clone(),
            waker: None,
        });
        CallPump { desk: self, key }
    }

    /// Asks the pump of the call `question` is made during; the answer arrives when the engine
    /// gives it, however long the person takes.
    ///
    /// # Errors
    /// [`NoCallOpen`] when no pump is open for that conversation and plugin.
    pub fn ask(&self, question: Q) -> Result<Asked<'_, Q, A>, NoCallOpen> {
        let mut state = lock(&self.state);
        let wakers: Vec<Option<Waker>> = state
            .pumps
            .iter_mut()
            .filter(|p| {
                &p.conversation == question.conversation() && &p.plugin == question.plugin()
            })
            .map(|p| p.waker.take())
            .collect();
        if wakers.is_empty() {
            return Err(NoCallOpen {
                plugin: question.plugin().clone(),
            });
        }
        state.next += 1;
        let key = state.next;
        let slot = Arc::new(Slot::new());
        state.waiting.push_back(Waiting {
            key,
            conversation: question.conversation().clone(),
            plugin: question.plugin().clone(),
            question,
            slot: slot.clone(),
        });
        drop(state);
        for waker in wakers.into_iter().flatten() {
            waker.wake();
        }
        Ok(Asked {
            desk: self,
            key,
            slot,
        })
    }
}

/// The engine's end of a tool call: takes the questions its plugin asks.
pub struct CallPump<'a, Q, A> {
    desk: &'a CallDesk<Q, A>,
    key: u64,
}

impl<Q: DeskQuestion, A> CallPump<'_, Q, A> {
    /// The next question, waiting for one; the oldest first.
    pub async fn next(&self) -> Taken<Q, A> {
        std::future::poll_fn(|cx| {
            let mut state = lock(&self.desk.state);
            let Some(pump) = state.pumps.iter().find(|p| p.key == self.key) else {
                return Poll::Pending;
            };
            let (conversation, plugin) = (pump.conversation.clone(), pump.plugin.clone());
            let at = state
                .waiting
                .iter()
                .position(|w| w.conversation == conversation && w.plugin == plugin);
            if let Some(at) = at
                && let Some(w) = state.waiting.remove(at)
            {
                return Poll::Ready(Taken {
                    question: w.question,
                    slot: Some(w.slot),
                });
            }
            if let Some(p) = state.pumps.iter_mut().find(|p| p.key == self.key) {
                p.waker = Some(cx.waker().clone());
            }
            Poll::Pending
        })
        .await
    }
}

impl<Q, A> Drop for CallPump<'_, Q, A> {
    fn drop(&mut self) {
        let mut state = lock(&self.desk.state);
        let Some(at) = state.pumps.iter().position(|p| p.key == self.key) else {
            return;
        };
        let gone = state.pumps.remove(at);
        let another_open = state
            .pumps
            .iter()
            .any(|p| p.conversation == gone.conversation && p.plugin == gone.plugin);
        if another_open {
            return;
        }
        let mut left = Vec::new();
        state.waiting.retain(|w| {
            let mine = w.conversation == gone.conversation && w.plugin == gone.plugin;
            if mine {
                left.push(w.slot.clone());
            }
            !mine
        });
        drop(state);
        for slot in left {
            slot.settle(None);
        }
    }
}

/// A question the engine took: answer it with [`Taken::answer`]; dropped unanswered, the host
/// gets [`DeskAnswer::abandoned`].
pub struct Taken<Q, A> {
    /// What was asked.
    pub question: Q,
    slot: Option<Arc<Slot<A>>>,
}

impl<Q, A> Taken<Q, A> {
    /// Gives the host its answer.
    pub fn answer(mut self, answer: A) {
        if let Some(slot) = self.slot.take() {
            slot.settle(Some(answer));
        }
    }
}

impl<Q, A> Drop for Taken<Q, A> {
    fn drop(&mut self) {
        if let Some(slot) = self.slot.take() {
            slot.settle(None);
        }
    }
}

/// A question asked, waiting for its answer. Dropped before it is answered, the question is
/// withdrawn.
pub struct Asked<'a, Q, A> {
    desk: &'a CallDesk<Q, A>,
    key: u64,
    slot: Arc<Slot<A>>,
}

impl<Q, A: DeskAnswer> Future for Asked<'_, Q, A> {
    type Output = A;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<A> {
        let mut state = lock(&self.slot.0);
        if let Some(answer) = state.answer.take() {
            return Poll::Ready(answer);
        }
        if state.abandoned {
            return Poll::Ready(A::abandoned());
        }
        state.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

impl<Q, A> Drop for Asked<'_, Q, A> {
    fn drop(&mut self) {
        lock(&self.desk.state).waiting.retain(|w| w.key != self.key);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;
    use crate::fakes::block_on;
    use futures_util::FutureExt;

    struct Q(ConversationId, PluginId);

    impl DeskQuestion for Q {
        fn conversation(&self) -> &ConversationId {
            &self.0
        }
        fn plugin(&self) -> &PluginId {
            &self.1
        }
    }

    #[derive(Debug, PartialEq)]
    enum A {
        Yes,
        Gone,
    }

    impl DeskAnswer for A {
        fn abandoned() -> Self {
            Self::Gone
        }
    }

    fn conv() -> ConversationId {
        ConversationId::parse("c_01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap()
    }

    fn q(plugin: &str) -> Q {
        Q(conv(), PluginId::parse(plugin).unwrap())
    }

    #[test]
    fn a_question_reaches_the_pump_of_its_call_and_its_answer_the_host() {
        let desk = CallDesk::<Q, A>::default();
        assert!(desk.ask(q("deploy")).is_err(), "no call under way");
        let pump = desk.pump(&conv(), &PluginId::parse("deploy").unwrap());
        assert!(desk.ask(q("other")).is_err(), "another plugin's call");
        let asked = desk.ask(q("deploy")).unwrap();
        block_on(pump.next()).answer(A::Yes);
        assert_eq!(block_on(asked), A::Yes);
    }

    #[test]
    fn a_question_let_go_or_left_by_its_call_is_abandoned() {
        let desk = CallDesk::<Q, A>::default();
        let pump = desk.pump(&conv(), &PluginId::parse("deploy").unwrap());
        let asked = desk.ask(q("deploy")).unwrap();
        drop(block_on(pump.next()));
        assert_eq!(block_on(asked), A::Gone, "taken, then dropped");
        let asked = desk.ask(q("deploy")).unwrap();
        drop(pump);
        assert_eq!(block_on(asked), A::Gone, "its call closed");
    }

    #[test]
    fn a_withdrawn_question_is_not_taken() {
        let desk = CallDesk::<Q, A>::default();
        let pump = desk.pump(&conv(), &PluginId::parse("deploy").unwrap());
        drop(desk.ask(q("deploy")).unwrap());
        assert!(pump.next().now_or_never().is_none());
    }
}
