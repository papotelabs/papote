//! What the engine shows: the snapshots a topic starts from and the patches published after a
//! change (a conversation's header, a card, a rating).

use super::{Engine, EngineError};
use crate::card::Card;
use crate::conversation::Conversation;
use crate::feedback::{Feedback, feedback_key};
use crate::ids::{ConversationId, MessageId, WorkspaceSlug};
use crate::path;
use crate::view::{ConversationSnapshot, PatchOp, Topic, WorkspaceSnapshot};

impl Engine {
    /// The snapshot of `conversation/<id>`.
    pub async fn conversation_snapshot(
        &self,
        id: &ConversationId,
    ) -> Result<ConversationSnapshot, EngineError> {
        let conversation = self.with_place_wait(self.conversation(id).await?);
        let messages = self.ports.store.messages(id).await?;
        let cards = self.ports.store.cards(id).await?;
        let turns = self.ports.store.turns(id).await?;
        let feedback = self.ports.store.feedback(id).await?;
        Ok(ConversationSnapshot {
            feedback: feedback.into_iter().map(|f| (f.key(), f)).collect(),
            conversation,
            messages: messages.into_iter().map(|m| (m.id.clone(), m)).collect(),
            cards: cards.into_iter().map(|k| (k.id.clone(), k)).collect(),
            turns: turns.into_iter().map(|r| (r.id.clone(), r)).collect(),
        })
    }

    /// The snapshot of `workspace/<slug>`.
    pub async fn workspace_snapshot(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<WorkspaceSnapshot, EngineError> {
        let workspace = self.workspace(slug).await?;
        let conversations = self.ports.store.conversations(slug).await?;
        let agent_defaults = self.ports.store.agent_defaults(slug).await?;
        let general_agent_default = self.ports.store.general_agent_default(slug).await?;
        let prepared = self.ports.store.prepared_presets(slug).await?;
        Ok(WorkspaceSnapshot {
            workspace,
            conversations: conversations
                .into_iter()
                .map(|c| (c.id.clone(), Some(self.with_place_wait(c))))
                .collect(),
            agent_defaults: agent_defaults
                .into_iter()
                .map(|(agent, d)| (agent, Some(d)))
                .collect(),
            general_agent_default,
            prepared: prepared.into_iter().map(|(id, c)| (id, Some(c))).collect(),
        })
    }

    /// Publishes a header on its own topic, on `conversations` (every one), and on its
    /// workspace's topic when it has one. An automation's hidden run
    /// ([`Conversation::automation`]) is published on its own topic alone: no list holds it.
    /// Its state is the one shown ([`Engine::shown_state`]): a card waiting for the person
    /// shows it `needs-you` though the copy given says `working`. So is its wait for a place
    /// ([`Engine::place_wait_of`]), which the copy given never holds.
    pub(super) fn publish_conversation(&self, conv: &Conversation) {
        // The items plugins attached are not the loop's to say: it may hold a header loaded
        // before the last change ([`Engine::plugin_change_meta`]).
        let with_meta = self.overlay_meta(conv);
        let conv = with_meta.as_ref().unwrap_or(conv);
        let shown;
        let state = self.shown_state(conv);
        let waiting = self.place_wait_of(&conv.id);
        let conv = if state == conv.state && waiting == conv.waiting_for_place_since {
            conv
        } else {
            shown = Conversation {
                state,
                waiting_for_place_since: waiting,
                ..conv.clone()
            };
            &shown
        };
        self.ports.sink.publish(
            &Topic::Conversation(conv.id.clone()),
            vec![PatchOp::set(path!["conversation"], conv)],
        );
        if conv.automation.is_some() {
            return;
        }
        let in_list = || PatchOp::set(path!["conversations", conv.id.to_string()], conv);
        self.ports
            .sink
            .publish(&Topic::Conversations, vec![in_list()]);
        if let Some(slug) = &conv.workspace {
            self.ports
                .sink
                .publish(&Topic::Workspace(slug.clone()), vec![in_list()]);
        }
    }

    /// Publishes a rating whole, at `["feedback", key]`.
    pub(super) fn publish_feedback(&self, f: &Feedback) {
        self.ports.sink.publish(
            &Topic::Conversation(f.conversation_id.clone()),
            vec![PatchOp::set(path!["feedback", f.key()], f)],
        );
    }

    /// Publishes that a rating is gone: `null` at `["feedback", key]`.
    pub(super) fn publish_feedback_removed(
        &self,
        conv: &ConversationId,
        message: Option<&MessageId>,
    ) {
        self.ports.sink.publish(
            &Topic::Conversation(conv.clone()),
            vec![PatchOp::set(
                path!["feedback", feedback_key(message)],
                &serde_json::Value::Null,
            )],
        );
    }

    pub(super) fn publish_card(&self, card: &Card) {
        self.ports.sink.publish(
            &Topic::Conversation(card.conversation_id.clone()),
            vec![PatchOp::set(path!["cards", card.id.to_string()], card)],
        );
    }
}
