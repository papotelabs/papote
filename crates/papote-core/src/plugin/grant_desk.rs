//! Where a plugin's not-listed access waits for the agent's approval level (wiki: Permissions
//! and approval levels › 5, step ③).
//!
//! The plugin host and the engine meet on one [`GrantDesk`]:
//! - the engine opens a [`Pump`] around each plugin tool call of a conversation and polls
//!   [`Pump::next`] while the call runs;
//! - the host, when the plugin's runner asks for something its permissions do not list, calls
//!   [`GrantDesk::ask`]: the question reaches the pump of the call it serves, and the host waits
//!   for the answer. With no pump (a timer, a view acting alone, an engine that listens to
//!   nobody) nobody can be asked and `ask` says so at once.
//!
//! The engine never spawns, so the waiting is done by futures polled inside the tool call, and
//! the desk needs no runtime: it keeps wakers and answers, nothing else.

use super::names::PluginId;
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::permission_items::Act;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

/// The request a runner sends the core when its plugin reaches something its permissions do not
/// list (params: [`GrantAskParams`], relayed with the id of the message served as the
/// `browser.*` requests are; the answer: [`GrantAskAnswer`]). The call waits for it.
pub const GRANT_ASK: &str = "grant.ask";

/// What the runner asks: the item of what the plugin reached, as a value (`network:https://x`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrantAskParams {
    /// The item, `kind:target`.
    pub item: String,
}

/// What the core answers a `grant.ask`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "answer", rename_all = "kebab-case")]
pub enum GrantAskAnswer {
    /// The access may go on: the runner has been sent its widened grant already.
    Granted,
    /// Refused, for this reason: blocked, declined or denied. The runner refuses the access
    /// and raises no card of its own.
    Refused {
        /// Why, for the plugin's error text.
        message: String,
    },
    /// Nobody could be asked (no agent's tool call is under way): the runner refuses and
    /// reports the refusal as before.
    Unavailable,
}

/// What a runner reached that its plugin's permissions do not list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantAsk {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// The plugin.
    pub plugin: PluginId,
    /// The conversation whose tool call the plugin is serving.
    pub conversation: ConversationId,
    /// What it reached: a value, such as `network:https://quay.io`.
    pub act: Act,
}

/// The answer to a [`GrantAsk`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrantAnswer {
    /// The access goes on: the item was added to Granted, or lent for the turn.
    Granted,
    /// The access is refused, for this reason.
    Refused(String),
}

/// Why [`GrantDesk::ask`] did not ask.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("no tool call of {plugin} for that conversation is under way, so nobody can be asked")]
pub struct NobodyAsked {
    plugin: PluginId,
}

/// The questions waiting for an answer, and the pumps that serve them.
#[derive(Default)]
pub struct GrantDesk {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    next: u64,
    pumps: Vec<PumpEntry>,
    waiting: VecDeque<Waiting>,
}

struct PumpEntry {
    key: u64,
    conversation: ConversationId,
    plugin: PluginId,
    waker: Option<Waker>,
}

struct Waiting {
    key: u64,
    ask: GrantAsk,
    slot: Arc<Slot>,
}

/// Where an answer is left for the host.
#[derive(Default)]
struct Slot(Mutex<SlotState>);

#[derive(Default)]
struct SlotState {
    answer: Option<GrantAnswer>,
    waker: Option<Waker>,
    /// The engine let the question go without answering it.
    abandoned: bool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl GrantDesk {
    /// Opens a pump for a tool call of `plugin` made by a turn of `conversation`, closed when
    /// dropped (the questions of the pair not taken are refused then, unless another call of
    /// the pair is still open: [`GrantDesk::ask`]).
    pub fn pump(&self, conversation: &ConversationId, plugin: &PluginId) -> Pump<'_> {
        let mut state = lock(&self.state);
        state.next += 1;
        let key = state.next;
        state.pumps.push(PumpEntry {
            key,
            conversation: conversation.clone(),
            plugin: plugin.clone(),
            waker: None,
        });
        Pump { desk: self, key }
    }

    /// Asks the pump of the call `ask` is made during. The answer arrives when the engine gives
    /// it, however long the person takes.
    ///
    /// A question names its conversation and plugin, not its call: while two calls of one
    /// plugin are open in a conversation (the engine runs them one after another today), it
    /// goes to whichever of their pumps takes it first, and is refused only once the last of
    /// them closes. Both serve the same conversation's approval level, so either answers it.
    ///
    /// # Errors
    /// [`NobodyAsked`] when no pump is open for that conversation and plugin.
    pub fn ask(&self, ask: GrantAsk) -> Result<Asked<'_>, NobodyAsked> {
        let mut state = lock(&self.state);
        let wakers: Vec<Option<Waker>> = state
            .pumps
            .iter_mut()
            .filter(|p| p.conversation == ask.conversation && p.plugin == ask.plugin)
            .map(|p| p.waker.take())
            .collect();
        if wakers.is_empty() {
            return Err(NobodyAsked { plugin: ask.plugin });
        }
        state.next += 1;
        let key = state.next;
        let slot = Arc::new(Slot::default());
        state.waiting.push_back(Waiting {
            key,
            ask,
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
pub struct Pump<'a> {
    desk: &'a GrantDesk,
    key: u64,
}

impl Pump<'_> {
    /// The next question, waiting for one; the oldest first.
    pub async fn next(&self) -> Question {
        std::future::poll_fn(|cx| {
            let mut state = lock(&self.desk.state);
            let (conversation, plugin) = match state.pumps.iter().find(|p| p.key == self.key) {
                Some(p) => (p.conversation.clone(), p.plugin.clone()),
                None => return Poll::Pending,
            };
            let at = state
                .waiting
                .iter()
                .position(|w| w.ask.conversation == conversation && w.ask.plugin == plugin);
            if let Some(at) = at
                && let Some(w) = state.waiting.remove(at)
            {
                return Poll::Ready(Question {
                    ask: w.ask,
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

impl Drop for Pump<'_> {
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
            // Another call of the pair serves its questions now (`ask` woke every pump).
            return;
        }
        let mut left = Vec::new();
        state.waiting.retain(|w| {
            let mine = w.ask.conversation == gone.conversation && w.ask.plugin == gone.plugin;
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

/// A question the engine took: answer it with [`Question::answer`].
pub struct Question {
    /// What was asked.
    pub ask: GrantAsk,
    slot: Option<Arc<Slot>>,
}

impl Question {
    /// Gives the host its answer.
    pub fn answer(mut self, answer: GrantAnswer) {
        if let Some(slot) = self.slot.take() {
            slot.settle(Some(answer));
        }
    }
}

impl Drop for Question {
    fn drop(&mut self) {
        if let Some(slot) = self.slot.take() {
            slot.settle(None);
        }
    }
}

impl Slot {
    /// Leaves `answer`, or, with `None`, marks the question abandoned; wakes the host.
    fn settle(&self, answer: Option<GrantAnswer>) {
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

/// A question asked, waiting for its answer. Dropped before it is answered, the question is
/// withdrawn.
pub struct Asked<'a> {
    desk: &'a GrantDesk,
    key: u64,
    slot: Arc<Slot>,
}

impl Future for Asked<'_> {
    type Output = GrantAnswer;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<GrantAnswer> {
        let mut state = lock(&self.slot.0);
        if let Some(answer) = state.answer.take() {
            return Poll::Ready(answer);
        }
        if state.abandoned {
            return Poll::Ready(GrantAnswer::Refused(
                "the tool call ended before the person answered".into(),
            ));
        }
        state.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        lock(&self.desk.state).waiting.retain(|w| w.key != self.key);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;
    use crate::fakes::block_on;
    use futures_util::future::{FutureExt, join};

    /// `c1` and `c2` are two valid conversation ids.
    fn conv(id: &str) -> ConversationId {
        let ulid = match id {
            "c1" => "01ARZ3NDEKTSV4RRFFQ69G5FAV",
            _ => "01ARZ3NDEKTSV4RRFFQ69G5FAW",
        };
        ConversationId::parse(&format!("c_{ulid}")).unwrap()
    }

    fn ask(conversation: &str, plugin: &str) -> GrantAsk {
        GrantAsk {
            workspace: WorkspaceSlug::parse("main").unwrap(),
            plugin: PluginId::parse(plugin).unwrap(),
            conversation: conv(conversation),
            act: Act::parse("network:https://quay.io").unwrap(),
        }
    }

    #[test]
    fn nobody_is_asked_without_a_call_under_way() {
        let desk = GrantDesk::default();
        assert!(desk.ask(ask("c1", "docker")).is_err());
        let _pump = desk.pump(&conv("c1"), &PluginId::parse("docker").unwrap());
        assert!(
            desk.ask(ask("c2", "docker")).is_err(),
            "another conversation"
        );
        assert!(desk.ask(ask("c1", "git")).is_err(), "another plugin");
        assert!(desk.ask(ask("c1", "docker")).is_ok());
    }

    #[test]
    fn the_pump_takes_a_question_and_its_answer_reaches_the_host() {
        let desk = GrantDesk::default();
        let pump = desk.pump(&conv("c1"), &PluginId::parse("docker").unwrap());
        let host = async { desk.ask(ask("c1", "docker")).unwrap().await };
        let engine = async {
            let q = pump.next().await;
            assert_eq!(q.ask.act.to_string(), "network:https://quay.io");
            q.answer(GrantAnswer::Granted);
        };
        let (answer, ()) = block_on(join(host, engine));
        assert_eq!(answer, GrantAnswer::Granted);
    }

    #[test]
    fn a_question_asked_before_the_pump_polls_is_kept() {
        let desk = GrantDesk::default();
        let pump = desk.pump(&conv("c1"), &PluginId::parse("docker").unwrap());
        let asked = desk.ask(ask("c1", "docker")).unwrap();
        let q = block_on(pump.next());
        q.answer(GrantAnswer::Refused("no".into()));
        assert_eq!(block_on(asked), GrantAnswer::Refused("no".into()));
    }

    #[test]
    fn a_question_let_go_is_refused() {
        let desk = GrantDesk::default();
        let pump = desk.pump(&conv("c1"), &PluginId::parse("docker").unwrap());
        let asked = desk.ask(ask("c1", "docker")).unwrap();
        drop(block_on(pump.next()));
        assert!(matches!(block_on(asked), GrantAnswer::Refused(_)));
    }

    #[test]
    fn closing_the_pump_refuses_what_it_had_not_taken() {
        let desk = GrantDesk::default();
        let pump = desk.pump(&conv("c1"), &PluginId::parse("docker").unwrap());
        let asked = desk.ask(ask("c1", "docker")).unwrap();
        drop(pump);
        assert!(matches!(block_on(asked), GrantAnswer::Refused(_)));
    }

    #[test]
    fn closing_one_of_two_calls_of_a_plugin_leaves_the_other_its_questions() {
        let desk = GrantDesk::default();
        let docker = PluginId::parse("docker").unwrap();
        let first = desk.pump(&conv("c1"), &docker);
        let second = desk.pump(&conv("c1"), &docker);
        let asked = desk.ask(ask("c1", "docker")).unwrap();
        drop(first);
        let q = second.next().now_or_never().unwrap();
        q.answer(GrantAnswer::Granted);
        assert_eq!(block_on(asked), GrantAnswer::Granted);
        // The last call of the pair closing refuses what is left.
        let asked = desk.ask(ask("c1", "docker")).unwrap();
        drop(second);
        assert!(matches!(block_on(asked), GrantAnswer::Refused(_)));
    }

    #[test]
    fn a_withdrawn_question_is_not_taken() {
        let desk = GrantDesk::default();
        let pump = desk.pump(&conv("c1"), &PluginId::parse("docker").unwrap());
        drop(desk.ask(ask("c1", "docker")).unwrap());
        assert!(pump.next().now_or_never().is_none());
    }
}
