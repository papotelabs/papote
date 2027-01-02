//! The records of the secret conversations, in memory: what [`super::SecretConversations`]
//! keeps instead of the database.

use crate::card::Card;
use crate::conversation::{Conversation, Turn};
use crate::feedback::{Feedback, feedback_key};
use crate::ids::{CardId, ConversationId, RunId};
use crate::message::Message;
use crate::store::ChangeSet;
use std::collections::{BTreeMap, BTreeSet};

/// Everything kept of the secret conversations. Nothing here is ever written anywhere.
#[derive(Debug, Default)]
pub(super) struct Tables {
    pub conversations: BTreeMap<ConversationId, Conversation>,
    /// Messages by id (which sort by creation time).
    pub messages: BTreeMap<String, Message>,
    pub turns: BTreeMap<RunId, Turn>,
    pub cards: BTreeMap<CardId, Card>,
    /// Ratings, by conversation and target key.
    pub feedback: BTreeMap<(ConversationId, String), Feedback>,
    /// Secret conversations that were wiped: a late write for one is dropped, never routed to
    /// the database. Ids only.
    pub wiped: BTreeSet<ConversationId>,
}

impl Tables {
    /// Whether `id` was a secret conversation that is now wiped.
    pub fn is_wiped(&self, id: &ConversationId) -> bool {
        self.wiped.contains(id)
    }

    /// Whether `id` is a secret conversation held here.
    pub fn holds(&self, id: &ConversationId) -> bool {
        self.conversations.contains_key(id)
    }

    /// Sets the header's message count from the messages held, as the stores on disk do.
    fn count_messages(&mut self, id: &ConversationId) {
        let held = self
            .messages
            .values()
            .filter(|m| &m.conversation_id == id)
            .count();
        if let Some(conv) = self.conversations.get_mut(id) {
            conv.message_count = u32::try_from(held).unwrap_or(u32::MAX);
        }
    }

    /// Writes the part of a commit that belongs to the secret conversations.
    pub fn apply(&mut self, changes: ChangeSet) {
        let mut touched: Vec<ConversationId> = Vec::new();
        for mut c in changes.conversations {
            touched.push(c.id.clone());
            c.secret = true;
            // As the stores on disk do: a saved header never changes the items plugins attached.
            if let Some(saved) = self.conversations.get(&c.id) {
                c.meta = saved.meta.clone();
            }
            self.conversations.insert(c.id.clone(), c);
        }
        for (id, items) in changes.conversation_meta {
            if let Some(conv) = self.conversations.get_mut(&id) {
                conv.meta = items;
            }
        }
        for (conv, m) in changes.messages_removed {
            self.messages.remove(m.as_str());
            touched.push(conv);
        }
        for m in changes.messages {
            touched.push(m.conversation_id.clone());
            self.messages.insert(m.id.to_string(), m);
        }
        for id in touched {
            self.count_messages(&id);
        }
        for r in changes.turns {
            self.turns.insert(r.id.clone(), r);
        }
        for k in changes.cards {
            self.cards.insert(k.id.clone(), k);
        }
        for (conv, message) in changes.feedback_removed {
            self.feedback
                .remove(&(conv, feedback_key(message.as_ref())));
        }
        for f in changes.feedback {
            self.feedback
                .insert((f.conversation_id.clone(), f.key()), f);
        }
    }

    /// Forgets conversation `id` and everything kept for it.
    pub fn remove(&mut self, id: &ConversationId) {
        if self.conversations.remove(id).is_some() {
            self.wiped.insert(id.clone());
        }
        self.messages.retain(|_, m| &m.conversation_id != id);
        self.turns.retain(|_, r| &r.conversation_id != id);
        self.cards.retain(|_, k| &k.conversation_id != id);
        self.feedback.retain(|(c, _), _| c != id);
    }
}
