//! Conversations outside any workspace, started from Home: what they run with, the
//! `conversations` topic that lists every conversation, and the one-way move into a workspace.
//!
//! What the Assistant is told there is its Home file ([`crate::agents::home`], read by
//! [`Engine::run_agent`]): what it lacks, and that its first move, when a request needs more
//! than an answer, is to make a workspace.

use super::drive::Run;
use super::{Engine, EngineError};
use crate::conversation::{Conversation, ConversationState, WorkspaceSettings};
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::store::ChangeSet;
use crate::view::ConversationsSnapshot;

impl Engine {
    /// The per-turn cap a conversation runs under: its workspace's settings, or the defaults
    /// outside any workspace (no cap on steps or cost; not editable there for now).
    pub(super) async fn settings_of(
        &self,
        conv: &Conversation,
    ) -> Result<WorkspaceSettings, EngineError> {
        match &conv.workspace {
            Some(slug) => Ok(self.workspace(slug).await?.settings),
            None => Ok(WorkspaceSettings::default()),
        }
    }

    /// Publishes the header a tool call of `run` changed, once saved. When the call moved the
    /// conversation into a workspace (`papote.create_workspace`), the run's agent, taken
    /// outside any, is taken again there: the turn's next step is the workspace's Assistant
    /// (its override, when the folder opened holds one that loads) with the workspace's tools,
    /// no longer the Home file. The one case where a turn changes agent without a handoff.
    pub(super) async fn publish_header(&self, run: &mut Run) -> Result<(), EngineError> {
        self.publish_conversation(&run.conv);
        if run.agent.outside && run.conv.workspace.is_some() {
            let slug = run.conv.workspace.as_ref();
            run.agent = self
                .turn_agent(slug, &run.conv, &run.turn, &run.choice.agent)
                .await?;
        }
        Ok(())
    }

    /// The snapshot of `conversations`: every conversation, keyed by id.
    pub async fn conversations_snapshot(&self) -> Result<ConversationsSnapshot, EngineError> {
        let all = self.ports.store.all_conversations().await?;
        Ok(ConversationsSnapshot {
            conversations: all
                .into_iter()
                .map(|c| (c.id.clone(), Some(self.with_place_wait(c))))
                .collect(),
        })
    }

    /// Moves a conversation outside any workspace into `slug`. One way only: a conversation
    /// already in a workspace is refused (`Conflict`), and so is one that is not on the
    /// person's turn (a turn runs or a card waits), or ended ([`EngineError::Ended`]: reopen it
    /// first). Everything else carries over unchanged
    /// (id, title, messages, cards, cost, provider, model); the workspace's plugins and cap
    /// apply from the next step. No working folder is made. Holds the conversation like
    /// [`Engine::send`], so a concurrent action gets `Busy`.
    pub async fn move_conversation(
        &self,
        id: &ConversationId,
        slug: &WorkspaceSlug,
    ) -> Result<Conversation, EngineError> {
        let _hold = self.hold(id)?;
        let mut conv = self.conversation(id).await?;
        self.workspace(slug).await?;
        // One already in a workspace is refused by `move_header`, whatever its state.
        let settled = matches!(
            conv.state,
            ConversationState::YourTurn | ConversationState::Done
        );
        if conv.state == ConversationState::Ended && conv.workspace.is_none() {
            return Err(EngineError::Ended);
        }
        if !settled && conv.workspace.is_none() {
            return Err(EngineError::Conflict(
                "a turn is running or waiting for a card; move it on your turn".into(),
            ));
        }
        self.move_header(&mut conv, slug)?;
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&conv);
        Ok(conv)
    }

    /// Points `conv` at `slug`, unsaved: the rule every move keeps, one way only (a
    /// conversation already in a workspace is refused with `Conflict`). `papote.create_workspace`
    /// uses it mid-turn, where the turn's own commit saves the header with the call's result.
    pub(super) fn move_header(
        &self,
        conv: &mut Conversation,
        slug: &WorkspaceSlug,
    ) -> Result<(), EngineError> {
        if let Some(current) = &conv.workspace {
            return Err(EngineError::Conflict(format!(
                "the conversation is already in workspace {current}; it cannot be moved"
            )));
        }
        conv.workspace = Some(slug.clone());
        conv.updated_at = self.ports.clock.now();
        Ok(())
    }
}
