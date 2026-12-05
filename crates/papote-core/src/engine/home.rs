//! Conversations outside any workspace, started from Home: what they run with, the
//! `conversations` topic that lists every conversation, and the one-way move into a workspace.

use super::{Engine, EngineError};
use crate::conversation::{Conversation, ConversationState, WorkspaceSettings};
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::store::ChangeSet;
use crate::view::ConversationsSnapshot;

/// Added to the instructions (to layer 1; layers 2 and 3 are empty there) of a conversation
/// outside any workspace, so the Assistant knows what it lacks and that its first move, when a
/// request needs more than an answer, is to make a workspace. It names no git or cloning: the
/// tool's own description keeps that for when the person brings up a repository.
pub const OUTSIDE_WORKSPACE_NOTE: &str = "No workspace is open in this conversation: you have no folder, no plugins and none of their tools. Answer directly what you can answer from what you know. When the request needs files, a folder, tools or plugins, or anything you cannot do from here, create a workspace for it with papote__create_workspace: it moves this conversation into the new workspace, where you can then add the plugins it needs. Choose the name yourself from the request, and use a new folder unless the person mentions a folder of theirs: then offer to open that existing folder. Ask the person only what you cannot infer.";

impl Engine {
    /// The per-turn cap a conversation runs under: its workspace's settings, or the defaults
    /// outside any workspace (100 steps, $5; not editable there for now).
    pub(super) async fn settings_of(
        &self,
        conv: &Conversation,
    ) -> Result<WorkspaceSettings, EngineError> {
        match &conv.workspace {
            Some(slug) => Ok(self.workspace(slug).await?.settings),
            None => Ok(WorkspaceSettings::default()),
        }
    }

    /// The snapshot of `conversations`: every conversation, keyed by id.
    pub async fn conversations_snapshot(&self) -> Result<ConversationsSnapshot, EngineError> {
        let all = self.ports.store.all_conversations().await?;
        Ok(ConversationsSnapshot {
            conversations: all.into_iter().map(|c| (c.id.clone(), Some(c))).collect(),
        })
    }

    /// Moves a conversation outside any workspace into `slug`. One way only: a conversation
    /// already in a workspace is refused (`Conflict`), and so is one that is not on the
    /// person's turn (a turn runs or a card waits). Everything else carries over unchanged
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
