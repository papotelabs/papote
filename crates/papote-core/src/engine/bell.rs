//! What the engine tells the person's bell ([`crate::notification`]): a `papote.notify` card
//! (`notify`), a turn suspended on a card that waits for them (`needs-you`), a turn that
//! completed on their turn (`turn-finished`, quoting one plain sentence of its last answer,
//! never its code or JSON); and when a `needs-you`'s card settles (answered,
//! declined, expired by a stop), its entry takes the outcome. Each is told after the change it
//! tells of is saved and published; a card that leaves its turn running (`permission-refused`)
//! is told as it is saved, the save being what puts the conversation at needs-you
//! ([`super::needs_you`]). A stop by the person raises nothing: they are there; nor does the
//! `interrupted` card that startup recovery makes ([`Engine::recover`]).
//!
//! A notification that cannot be saved is dropped: the bell is a courtesy, and the turn it
//! tells of is already saved; it never fails the turn.

use super::Engine;
use super::bell_sentence::plain_sentence;
use crate::card::{Card, CardBody};
use crate::conversation::Conversation;
use crate::ids::RunId;
use crate::message::{Block, Message, Role};
use crate::notification::{
    BODY_MAX, NewNotification, NotificationKind, Notifications, TITLE_MAX, clip,
};
use std::sync::Arc;

/// The title of a turn's notification when its conversation has none yet.
pub const UNTITLED: &str = "Untitled conversation";

impl Engine {
    /// Raises the person's notifications through `notifications`. Without it, nothing is
    /// raised (tests that do not look at the bell).
    pub fn with_notifications(mut self, notifications: Arc<Notifications>) -> Self {
        self.notifications = Some(notifications);
        self
    }

    /// The turn waits on `card`: `needs-you`, titled with the conversation, the card's text as
    /// its body.
    pub(super) async fn tell_needs_you(&self, conv: &Conversation, card: &Card) {
        let Some(mut new) = about(conv, NotificationKind::NeedsYou) else {
            return;
        };
        new.card = Some(card.id.clone());
        new.body = clip(&card.fallback, BODY_MAX, true);
        self.tell(new).await;
    }

    /// The turn `turn` completed on the person's turn: `turn-finished`, titled with the
    /// conversation, the first plain sentence of the turn's last answer as its body
    /// ([`super::bell_sentence`]); no body when that answer holds no prose (only code, a
    /// table, JSON).
    pub(super) async fn tell_turn_finished(
        &self,
        conv: &Conversation,
        history: &[Message],
        turn: &RunId,
    ) {
        let Some(mut new) = about(conv, NotificationKind::TurnFinished) else {
            return;
        };
        new.body = last_answer(history, turn)
            .and_then(plain_sentence)
            .and_then(|sentence| clip(&sentence, BODY_MAX, true));
        self.tell(new).await;
    }

    /// `papote.notify` showed `card`: `notify`, with the agent's title, body and button.
    pub(super) async fn tell_notified(&self, conv: &Conversation, card: &Card) {
        let CardBody::Notification(data) = &card.body else {
            return;
        };
        let Some(mut new) = about(conv, NotificationKind::Notify) else {
            return;
        };
        new.title = data.title.clone();
        new.body = data.body.clone();
        new.action = data.action.clone();
        new.card = Some(card.id.clone());
        self.tell(new).await;
    }

    /// A `notice` of the core about workspace `workspace` ([`super::instruction_watch`]).
    pub(super) async fn tell_notice(
        &self,
        workspace: &crate::ids::WorkspaceSlug,
        title: &str,
        body: &str,
    ) {
        let mut new = NewNotification::new(
            NotificationKind::Notice,
            clip(title, TITLE_MAX, true).unwrap_or_default(),
        );
        new.workspace = Some(workspace.clone());
        new.body = clip(body, BODY_MAX, true);
        self.tell(new).await;
    }

    /// `card` left `pending` (an answer, a stop): its `needs-you` entries take the outcome.
    pub(super) async fn tell_settled(&self, card: &Card) {
        if let Some(bell) = &self.notifications {
            // A courtesy, as a raise is (module doc).
            let _ = bell.settle(card).await;
        }
    }

    async fn tell(&self, new: NewNotification) {
        if let Some(bell) = &self.notifications {
            // Dropped when it cannot be saved (module doc).
            let _ = bell.raise(new).await;
        }
    }
}

/// A notification of `kind` about `conv`, titled with it. None about an automation's hidden
/// run: the bell tells the person of nothing they cannot see in a list.
fn about(conv: &Conversation, kind: NotificationKind) -> Option<NewNotification> {
    // Nor about a secret conversation: the bell is a record on disk.
    if conv.automation.is_some() || conv.secret {
        return None;
    }
    let title = clip(&conv.title, TITLE_MAX, true).unwrap_or_else(|| UNTITLED.to_owned());
    Some(NewNotification {
        workspace: conv.workspace.clone(),
        conversation: Some(conv.id.clone()),
        ..NewNotification::new(kind, title)
    })
}

/// The text of the last answer of `turn` that has any.
fn last_answer<'h>(history: &'h [Message], turn: &RunId) -> Option<&'h str> {
    history
        .iter()
        .rev()
        .filter(|m| &m.turn_id == turn && m.role == Role::Assistant)
        .flat_map(|m| m.blocks.iter().rev())
        .find_map(|b| match b {
            Block::Text { text } if !text.trim().is_empty() => Some(text.as_str()),
            _ => None,
        })
}
