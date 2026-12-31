//! The engine's side of `conversation.list` ([`crate::plugin::conversation_list`]): the
//! conversations of one workspace as its list shows them, with what a dashboard needs beside
//! each, read from the store without a message.
//!
//! What it reads: the workspace's headers (one read), then for each row answered only: its
//! turns, when it has a turn in progress or the query has `since`; its cards, when it needs the
//! person. A row's state is the one shown ([`Engine::shown_state`]).

use super::Engine;
use super::needs_you::in_progress;
use crate::card::CardStatus;
use crate::conversation::{Conversation, ConversationState, Turn};
use crate::ids::{RunId, WorkspaceSlug};
use crate::plugin::conversation_list::{
    ConversationList, ConversationQuery, TurnCaps, WaitingOn, row, select, spend_since, turn_now,
};
use crate::plugin::conversation_tags::TagRefusal;
use std::collections::HashMap;

fn unavailable(e: impl std::fmt::Display) -> TagRefusal {
    TagRefusal::Unavailable(e.to_string())
}

impl Engine {
    /// `conversation.list` for a plugin of `ws`: the conversations of `ws` alone (an automation's
    /// hidden run and a conversation pending deletion are in no list), filtered and limited by
    /// `q`, last active first, with the workspace's per-turn caps.
    pub async fn plugin_list_conversations(
        &self,
        ws: &WorkspaceSlug,
        q: &ConversationQuery,
    ) -> Result<ConversationList, TagRefusal> {
        let store = &self.ports.store;
        let settings = store.workspace(ws).await.map_err(unavailable)?;
        let caps = TurnCaps::of(&settings.map(|w| w.settings).unwrap_or_default());
        let all = store.conversations(ws).await.map_err(unavailable)?;
        let shown: Vec<(Conversation, ConversationState)> = all
            .into_iter()
            .filter(|c| c.workspace.as_ref() == Some(ws))
            .map(|c| {
                let state = self.shown_state(&c);
                (c, state)
            })
            .collect();
        let (page, total) = select(shown, q);
        let mut conversations = Vec::with_capacity(page.len());
        for (conv, state) in page {
            let going = matches!(
                state,
                ConversationState::Working
                    | ConversationState::NeedsYou
                    | ConversationState::Interrupted
            );
            let turns = if going || q.since.is_some() {
                store.turns(&conv.id).await.map_err(unavailable)?
            } else {
                Vec::new()
            };
            let waiting_on = if state == ConversationState::NeedsYou {
                Some(self.waiting_on(&conv, &turns).await?)
            } else {
                None
            };
            let turn = going.then(|| turn_now(&turns)).flatten();
            let spend = q.since.map(|since| spend_since(&turns, since));
            conversations.push(row(conv, state, turn, waiting_on, spend));
        }
        Ok(ConversationList {
            conversations,
            total: u32::try_from(total).unwrap_or(u32::MAX),
            caps,
        })
    }

    /// The family of the latest card of `conv` that waits for the person in a turn in
    /// progress; [`WaitingOn::Other`] when none is found (a header shown `needs-you` an
    /// instant before its card is read).
    async fn waiting_on(
        &self,
        conv: &Conversation,
        turns: &[Turn],
    ) -> Result<WaitingOn, TagRefusal> {
        let cards = self
            .ports
            .store
            .cards(&conv.id)
            .await
            .map_err(unavailable)?;
        let by_id: HashMap<RunId, Turn> = turns.iter().map(|t| (t.id.clone(), t.clone())).collect();
        let latest = cards
            .iter()
            .filter(|k| k.status == Some(CardStatus::Pending) && in_progress(&by_id, &k.turn_id))
            .max_by_key(|k| k.created_at);
        Ok(latest.map_or(WaitingOn::Other, |k| WaitingOn::of(&k.body)))
    }
}
