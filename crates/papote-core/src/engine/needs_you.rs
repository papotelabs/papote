//! A conversation **needs you** while a card of one of its turns in progress waits for the
//! person: a pending card whose top turn is running or waiting. Kept here, at the one place
//! everything is saved ([`Engine::commit`]), rather than by each path that raises a card:
//!
//! - A save that leaves the conversation `working` while such a card waits saves it
//!   `needs-you` instead, whoever saved it and whatever copy of it they held (the loop's own
//!   copy of the header still says `working` after a card was raised beside it). A save of
//!   such a card alone (a `permission-refused` card, which leaves the turn running) brings the
//!   header in, `needs-you`, and publishes it.
//! - A save that settles the last such card of a conversation left `needs-you` brings it back
//!   to `working`, unless the save sets the state itself (an answer that resumes or ends the
//!   turn does).
//! - A card that puts the conversation at needs-you this way rings the bell's `needs-you`; one
//!   saved with the conversation already set `needs-you` by its saver is that saver's to tell
//!   (a turn suspended on it, [`Engine::wait_on`]), or deliberately not told (recovery).
//! - What was found is kept in memory ([`super::lending::Permits::needs_you`]), so a header
//!   published from a stale copy is shown `needs-you` too ([`Engine::publish_conversation`]).
//!
//! A card of a turn that ended (completed, stopped) does not hold the conversation: the
//! person's turn follows the turn's end, and the card may still be answered from there.

use super::child_notice::StateChanges;
use super::{Engine, EngineError};
use crate::card::{Card, CardStatus};
use crate::conversation::{Conversation, ConversationState, Turn, TurnStatus};
use crate::ids::{CardId, ConversationId, MessageId, RunId};
use crate::path;
use crate::store::ChangeSet;
use crate::view::{PatchOp, Topic};
use std::collections::HashMap;

/// What a save found and changed of its conversations' states, acted on once it is saved.
#[derive(Default)]
struct Reflected {
    /// Headers the save brought in, their state changed: nobody else publishes them.
    added: Vec<Conversation>,
    /// Cards that put their conversation at needs-you through this save, for the bell.
    tell: Vec<(Conversation, Card)>,
    /// Whether each conversation looked at needs the person now.
    marks: Vec<(ConversationId, bool)>,
}

impl Engine {
    /// Saves `changes` in one transaction, its conversations' states kept in line with the
    /// cards that wait for the person (module doc), then publishes the turns it saved
    /// (`set ["turns", id]` on their conversation's topic) and the headers it brought in: every
    /// turn saved reaches the views here, so no caller can forget to. The other records are
    /// published by the callers.
    pub(super) async fn commit(&self, changes: ChangeSet) -> Result<(), EngineError> {
        self.commit_with(changes, true).await
    }

    /// [`Engine::commit`] that tells no parent of a started conversation's change of state
    /// ([`super::child_notice`]): recovery at startup.
    pub(super) async fn commit_quiet(&self, changes: ChangeSet) -> Result<(), EngineError> {
        self.commit_with(changes, false).await
    }

    async fn commit_with(&self, mut changes: ChangeSet, tell: bool) -> Result<(), EngineError> {
        let reflected = self.reflect_cards(&mut changes).await?;
        let turns = changes.turns.clone();
        // Read before the save: what a started conversation's parent is told is the change.
        let changing = if tell {
            self.state_changes(&changes.conversations, &changes.turns)
                .await
        } else {
            self.child_notes.forget_told(&changes.conversations);
            StateChanges::default()
        };
        let removed: Vec<MessageId> = changes
            .messages_removed
            .iter()
            .map(|(_, m)| m.clone())
            .collect();
        let saved = self.ports.store.commit(changes).await;
        if saved.is_err() {
            // Not saved, so not told: the change is told when it is saved. A parent's stop
            // stays noted, for the save that ends its turn.
            self.child_notes.untell(&changing.noted());
        }
        saved?;
        self.told_saved(&changing, &removed);
        {
            let mut permits = self.permits();
            for (conv, needs) in &reflected.marks {
                if *needs {
                    permits.needs_you.insert(conv.clone());
                } else {
                    permits.needs_you.remove(conv);
                }
            }
        }
        for turn in &turns {
            self.ports.sink.publish(
                &Topic::Conversation(turn.conversation_id.clone()),
                vec![PatchOp::set(path!["turns", turn.id.to_string()], turn)],
            );
        }
        for conv in &reflected.added {
            self.publish_conversation(conv);
        }
        for (conv, card) in &reflected.tell {
            self.tell_needs_you(conv, card).await;
        }
        for change in &changing.tell {
            self.notify_parent(change).await;
        }
        Ok(())
    }

    /// `conv` as it is shown: `needs-you` while its last save found a card waiting for the
    /// person, though the copy published says `working`.
    pub(super) fn shown_state(&self, conv: &Conversation) -> ConversationState {
        if conv.state == ConversationState::Working && self.permits().needs_you.contains(&conv.id) {
            ConversationState::NeedsYou
        } else {
            conv.state
        }
    }

    /// Sets the state of each conversation `changes` touches (by its header or a card) as the
    /// cards waiting for the person say (module doc).
    async fn reflect_cards(&self, changes: &mut ChangeSet) -> Result<Reflected, EngineError> {
        let mut ids: Vec<ConversationId> = Vec::new();
        let touched = changes
            .conversations
            .iter()
            .map(|c| &c.id)
            .chain(changes.cards.iter().map(|k| &k.conversation_id));
        for id in touched {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
        let mut out = Reflected::default();
        for id in &ids {
            self.reflect_one(changes, id, &mut out).await?;
        }
        Ok(out)
    }

    async fn reflect_one(
        &self,
        changes: &mut ChangeSet,
        id: &ConversationId,
        out: &mut Reflected,
    ) -> Result<(), EngineError> {
        let given = changes.conversations.iter().rposition(|c| &c.id == id);
        let mut conv = match given {
            Some(i) => changes.conversations[i].clone(),
            None => match self.ports.store.conversation(id).await? {
                Some(conv) => conv,
                None => return Ok(()),
            },
        };
        if !matches!(
            conv.state,
            ConversationState::Working | ConversationState::NeedsYou
        ) {
            out.marks.push((id.clone(), false));
            return Ok(());
        }
        let saved = self.ports.store.cards(id).await?;
        let turns = turns_after(self.ports.store.turns(id).await?, &changes.turns);
        let cards = cards_after(&saved, &changes.cards, id);
        let waiting: Vec<&CardId> = cards
            .values()
            .filter(|k| k.status == Some(CardStatus::Pending) && in_progress(&turns, &k.turn_id))
            .map(|k| &k.id)
            .collect();
        let needs = !waiting.is_empty();
        out.marks.push((id.clone(), needs));
        let was_pending = |k: &Card| {
            saved
                .iter()
                .any(|s| s.id == k.id && s.status == Some(CardStatus::Pending))
        };
        let ours = changes.cards.iter().filter(|k| &k.conversation_id == id);
        let settled = ours
            .clone()
            .any(|k| k.status != Some(CardStatus::Pending) && was_pending(k));
        let raised: Vec<Card> = ours
            .filter(|k| waiting.contains(&&k.id) && !was_pending(k))
            .cloned()
            .collect();
        let set_by_saver = given.is_some() && conv.state == ConversationState::NeedsYou;
        let next = match conv.state {
            ConversationState::Working if needs => ConversationState::NeedsYou,
            ConversationState::NeedsYou if !needs && settled && given.is_none() => {
                ConversationState::Working
            }
            state => state,
        };
        if next != conv.state {
            conv.state = next;
            match given {
                Some(i) => changes.conversations[i].state = next,
                None => {
                    conv.updated_at = self.ports.clock.now();
                    changes.conversations.push(conv.clone());
                    out.added.push(conv.clone());
                }
            }
        }
        if !set_by_saver && conv.state == ConversationState::NeedsYou {
            out.tell
                .extend(raised.into_iter().map(|card| (conv.clone(), card)));
        }
        Ok(())
    }
}

/// The conversation's turns as `changed` leaves them.
pub(super) fn turns_after(saved: Vec<Turn>, changed: &[Turn]) -> HashMap<RunId, Turn> {
    let mut turns: HashMap<RunId, Turn> = saved.into_iter().map(|t| (t.id.clone(), t)).collect();
    for turn in changed {
        turns.insert(turn.id.clone(), turn.clone());
    }
    turns
}

/// Conversation `conv`'s cards as `changed` leaves them.
fn cards_after<'a>(
    saved: &'a [Card],
    changed: &'a [Card],
    conv: &ConversationId,
) -> HashMap<&'a CardId, &'a Card> {
    let mut cards: HashMap<&CardId, &Card> = saved.iter().map(|k| (&k.id, k)).collect();
    for card in changed.iter().filter(|k| &k.conversation_id == conv) {
        cards.insert(&card.id, card);
    }
    cards
}

/// Whether the top turn of `turn`'s calls is running or waiting: a card of a nested run that
/// ended still waits for the person while its caller goes on.
pub(super) fn in_progress(turns: &HashMap<RunId, Turn>, turn: &RunId) -> bool {
    let mut at = turns.get(turn);
    // Bounded by the turns there are: a parent loop cannot hold it.
    for _ in 0..=turns.len() {
        let Some(t) = at else { return false };
        match &t.parent {
            Some(parent) => at = turns.get(&parent.turn),
            None => return matches!(t.status, TurnStatus::Running | TurnStatus::Waiting),
        }
    }
    false
}
