//! `papote.send_message` with `wait: true` ([`crate::send_message_wait`]): once the message is
//! delivered, the sending call waits for the end of the turn that reads it in the other
//! conversation, and returns how it ended.
//!
//! - **Which turn.** The one the message started in an idle conversation; otherwise the turn
//!   that reads it from the queue, the one in progress or the next. Each save that reads queued
//!   messages marks them being read before it runs and names its turn once it succeeded
//!   ([`Waits::reading`], [`reads`]): a wait that looks meanwhile keeps waiting, and a save that
//!   failed leaves the message to the turn that reads it later. A reading dropped before its
//!   save answered leaves them perhaps read: gone from the store, the wait follows that turn
//!   when the store holds the read copy, else it was taken back. Still queued because that save
//!   never lands, a message stays taken on the queue desk until a restart (only a save that
//!   answers an error gives it back), so no turn reads it and a wait on it runs to its limit:
//!   given back, a save landing late would have it read twice.
//! - **When it is looked at.** Each time any conversation is let go ([`Waits::moved`], bumped
//!   by every hold's release and by each change of a read mark): a turn's end, its pause on a
//!   card, a close or a deletion all let their conversation go. The wait ends on the timer's
//!   limit, or on the waiting turn's Stop.
//! - **Cycles.** A waiting turn reads no message until its wait ends, so a wait on a
//!   conversation that waits, directly or down a chain, on the caller would never end: it is
//!   refused before the card and again, under the same lock as its registration, at delivery.

use super::drive::Run;
use super::signal::{Pulse, Raced, race_pulse};
use super::{Engine, EngineError, wire};
use crate::card::{Card, CardBody, CardStatus};
use crate::conversation::{ConversationState, TurnStatus};
use crate::ids::{ConversationId, MessageId, RunId};
use crate::message::{Block, MessageStatus, Role};
use crate::send_message::Outgoing;
use crate::send_message_wait::WaitEnd;
use crate::time::{Sleep, Timer};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

#[path = "send_message_reads.rs"]
mod reads;

use reads::{Followed, ReadBy};

/// The waits in progress, in memory: a restart ends them all (their turns are cut off).
#[derive(Debug, Default)]
pub(super) struct Waits {
    /// Each conversation whose turn waits for an answer, and the conversations it waits on
    /// (parallel calls of one step may wait on several at once, each its own entry).
    waiting: Mutex<HashMap<ConversationId, Vec<ConversationId>>>,
    /// How many waits follow each conversation's queue, and where each of its queued messages
    /// stands since ([`reads`]).
    reads: Mutex<Followed>,
    /// Bumped each time a conversation is let go, and each time a read mark changes: a waiter
    /// looks at its answer again.
    pub moved: Pulse,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // The maps stay valid even if a holder panicked.
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Waits {
    /// The chain that would close a cycle if `from` waited on `to`: `to`, then each
    /// conversation the previous one waits on, the last waiting on `from`. `None`: no cycle.
    fn cycle_in(
        waiting: &HashMap<ConversationId, Vec<ConversationId>>,
        from: &ConversationId,
        to: &ConversationId,
    ) -> Option<Vec<ConversationId>> {
        /// Depth first from `chain`'s last conversation; `seen` never revisits one (a loop that
        /// does not pass through `from` is never made, since each wait is checked).
        fn walk(
            waiting: &HashMap<ConversationId, Vec<ConversationId>>,
            from: &ConversationId,
            chain: &mut Vec<ConversationId>,
            seen: &mut HashSet<ConversationId>,
        ) -> bool {
            let Some(at) = chain.last().cloned() else {
                return false;
            };
            let Some(nexts) = waiting.get(&at) else {
                return false;
            };
            if nexts.contains(from) {
                return true;
            }
            for next in nexts {
                if !seen.insert(next.clone()) {
                    continue;
                }
                chain.push(next.clone());
                if walk(waiting, from, chain, seen) {
                    return true;
                }
                chain.pop();
            }
            false
        }
        let mut chain = vec![to.clone()];
        let mut seen = HashSet::from([to.clone()]);
        walk(waiting, from, &mut chain, &mut seen).then_some(chain)
    }

    /// [`Waits::cycle_in`] of the waits now.
    pub fn cycle(&self, from: &ConversationId, to: &ConversationId) -> Option<Vec<ConversationId>> {
        Self::cycle_in(&lock(&self.waiting), from, to)
    }

    /// Registers that `from` waits on `to` and follows `to`'s queue, unless that closes a
    /// cycle (its chain). Undone when the guard drops.
    pub fn begin(
        &self,
        from: &ConversationId,
        to: &ConversationId,
    ) -> Result<WaitGuard<'_>, Vec<ConversationId>> {
        let mut waiting = lock(&self.waiting);
        if let Some(chain) = Self::cycle_in(&waiting, from, to) {
            return Err(chain);
        }
        waiting.entry(from.clone()).or_default().push(to.clone());
        *lock(&self.reads).count.entry(to.clone()).or_default() += 1;
        Ok(WaitGuard {
            waits: self,
            from: from.clone(),
            to: to.clone(),
        })
    }
}

/// A wait registered by [`Waits::begin`].
pub(super) struct WaitGuard<'a> {
    waits: &'a Waits,
    from: ConversationId,
    to: ConversationId,
}

impl Drop for WaitGuard<'_> {
    fn drop(&mut self) {
        {
            // Only this wait's entry: another wait of the same conversation stays.
            let mut waiting = lock(&self.waits.waiting);
            if let Some(tos) = waiting.get_mut(&self.from) {
                if let Some(i) = tos.iter().position(|t| t == &self.to) {
                    tos.remove(i);
                }
                if tos.is_empty() {
                    waiting.remove(&self.from);
                }
            }
        }
        let mut reads = lock(&self.waits.reads);
        let left = match reads.count.get_mut(&self.to) {
            Some(n) => {
                *n = n.saturating_sub(1);
                *n
            }
            None => 0,
        };
        if left == 0 {
            reads.count.remove(&self.to);
            let to = &self.to;
            reads.read.retain(|_, (conv, _)| conv != to);
        }
    }
}

/// What the delivery made of the message.
pub(super) enum Delivered {
    /// It started this turn.
    Turn(RunId),
    /// It waits queued under this id.
    Queued(MessageId),
}

impl Engine {
    /// Bounds the waits of `papote.send_message` with `timer`. Without one, `wait: true` is
    /// refused: a wait with no limit could hold its turn for good. The plugin gateway gets the
    /// same timer, so a sign-out waits at most its limit for a busy workspace
    /// ([`PluginGateway::with_timer`](crate::plugin::gateway::PluginGateway::with_timer)).
    pub fn with_timer(mut self, timer: Arc<dyn Timer>) -> Self {
        self.gateway = self.gateway.clone().with_timer(timer.clone());
        self.timer = Some(timer);
        self
    }

    /// The minutes a call of `run` waits for its answer: `None` when it does not wait; the
    /// call's own, else the workspace's setting.
    pub(super) async fn wait_minutes(&self, run: &Run, out: &Outgoing) -> Option<u32> {
        if !out.wait {
            return None;
        }
        let setting = match self.settings_of(&run.conv).await {
            Ok(s) => s.message_wait_minutes,
            Err(_) => crate::send_message_wait::default_wait_minutes(),
        };
        Some(out.timeout_minutes.unwrap_or(setting))
    }

    /// Waits until the turn that reads `delivered` in `target` ends, `sleep` runs out or the
    /// waiting turn is stopped.
    pub(super) async fn wait_answer(
        &self,
        run: &Run,
        target: &ConversationId,
        delivered: &Delivered,
        mut sleep: Sleep,
        minutes: u32,
    ) -> WaitEnd {
        loop {
            // Read before looking, so a release in between is not missed.
            let seen = self.waits.moved.count();
            match self.answer_state(target, delivered).await {
                Ok(Some(end)) => return end,
                Ok(None) => {}
                Err(e) => return WaitEnd::Unreadable(e.to_string()),
            }
            match race_pulse(&run.signals.stop, &self.waits.moved, seen, &mut sleep).await {
                Raced::Done(()) => return WaitEnd::TimedOut { minutes },
                Raced::Raised if run.signals.interrupt.is_raised() => {
                    return WaitEnd::ShuttingDown;
                }
                Raced::Raised => return WaitEnd::WaitStopped,
                Raced::Pulsed => {}
            }
        }
    }

    /// How the wait stands: `None` while the turn that reads the message has not ended, and
    /// while a save that reads it runs ([`reads`]). A message neither queued nor read, nor
    /// perhaps read by a save the store holds, was taken back.
    pub(super) async fn answer_state(
        &self,
        target: &ConversationId,
        delivered: &Delivered,
    ) -> Result<Option<WaitEnd>, EngineError> {
        let Some(conv) = self.ports.store.conversation(target).await? else {
            return Ok(Some(WaitEnd::Gone));
        };
        let turn_id = match delivered {
            Delivered::Turn(turn) => turn.clone(),
            Delivered::Queued(m) => match self.waits.read_by(m) {
                ReadBy::Turn(turn) => turn,
                ReadBy::Being => return Ok(None),
                ReadBy::Nobody | ReadBy::Perhaps(_) => {
                    let messages = self.ports.store.messages(target).await?;
                    let holds = |id: &MessageId| messages.iter().find(|q| &q.id == id);
                    if holds(m).is_some_and(|q| q.status == MessageStatus::Queued) {
                        let closed = conv.state == ConversationState::Ended;
                        return Ok(closed.then_some(WaitEnd::Closed));
                    }
                    // Read while the queue was looked at: its reading is marked by now (it
                    // is marked before its save), being saved, saved or perhaps saved; a
                    // dropped reading's save landed when the store holds its copy.
                    match self.waits.read_by(m) {
                        ReadBy::Turn(turn) => turn,
                        ReadBy::Being => return Ok(None),
                        ReadBy::Perhaps(p) if holds(&p.copy).is_some() => p.turn,
                        ReadBy::Perhaps(_) | ReadBy::Nobody => {
                            return Ok(Some(WaitEnd::TakenBack));
                        }
                    }
                }
            },
        };
        let Some(turn) = self.ports.store.turn(&turn_id).await? else {
            return Ok(Some(WaitEnd::Gone));
        };
        let cards: Vec<Card> = match turn.status {
            TurnStatus::Waiting | TurnStatus::Stopped => {
                let all = self.ports.store.cards(target).await?;
                all.into_iter().filter(|c| c.turn_id == turn.id).collect()
            }
            TurnStatus::Running | TurnStatus::Completed => Vec::new(),
        };
        Ok(match turn.status {
            TurnStatus::Running => None,
            TurnStatus::Waiting => cards.iter().find_map(|c| match &c.body {
                CardBody::TurnFailed(data) if c.status == Some(CardStatus::Pending) => {
                    Some(WaitEnd::Failed {
                        reason: wire(&data.reason),
                        message: data.message.clone(),
                    })
                }
                _ => None,
            }),
            TurnStatus::Stopped => {
                let failed = cards.iter().find_map(|c| match &c.body {
                    CardBody::TurnFailed(data) => Some(WaitEnd::Failed {
                        reason: wire(&data.reason),
                        message: data.message.clone(),
                    }),
                    _ => None,
                });
                let capped = cards
                    .iter()
                    .any(|c| matches!(c.body, CardBody::BudgetPaused(_)));
                Some(match failed {
                    Some(failed) => failed,
                    None if capped => WaitEnd::Capped,
                    None if conv.state == ConversationState::Ended => WaitEnd::Closed,
                    None => WaitEnd::Stopped,
                })
            }
            TurnStatus::Completed => {
                let messages = self.ports.store.messages(target).await?;
                let last = messages.iter().rev().find(|m| {
                    m.turn_id == turn.id
                        && m.role == Role::Assistant
                        && m.status == MessageStatus::Complete
                });
                let text = last.map(|m| {
                    m.blocks
                        .iter()
                        .filter_map(|b| match b {
                            Block::Text { text } => Some(text.as_str()),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join("\n\n")
                });
                Some(WaitEnd::Answered {
                    agent: conv.agent.clone(),
                    text,
                })
            }
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;

    fn id(n: u8) -> ConversationId {
        ConversationId::parse(&format!("c_{n:026}")).unwrap()
    }

    #[test]
    fn a_wait_that_closes_a_chain_back_to_its_caller_is_refused() {
        let waits = Waits::default();
        let (a, b, c) = (id(1), id(2), id(3));
        let _ab = waits.begin(&a, &b).unwrap();
        // b waiting on a: a waits on b.
        assert_eq!(waits.cycle(&b, &a), Some(vec![a.clone()]));
        let bc = waits.begin(&b, &c).unwrap();
        // c waiting on a: a waits on b, b on c.
        assert_eq!(waits.begin(&c, &a).err(), Some(vec![a.clone(), b.clone()]));
        // Once b's wait ends, the chain is open again.
        drop(bc);
        assert_eq!(waits.cycle(&c, &a), None);
        assert!(waits.begin(&c, &a).is_ok());
    }

    #[test]
    fn two_waits_of_one_conversation_do_not_overwrite_each_other() {
        let waits = Waits::default();
        let (a, b, c) = (id(1), id(2), id(3));
        let ab = waits.begin(&a, &b).unwrap();
        let ac = waits.begin(&a, &c).unwrap();
        // Both are known: c and b each wait on a, through a's two waits.
        assert_eq!(waits.cycle(&b, &a), Some(vec![a.clone()]));
        assert_eq!(waits.cycle(&c, &a), Some(vec![a.clone()]));
        // Ending one leaves the other, and the map is empty once both ended.
        drop(ab);
        assert_eq!(waits.cycle(&c, &a), Some(vec![a.clone()]));
        assert_eq!(waits.cycle(&b, &a), None);
        drop(ac);
        assert!(lock(&waits.waiting).is_empty());
    }
}
