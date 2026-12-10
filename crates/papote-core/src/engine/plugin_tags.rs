//! The engine's side of [`PluginConversations`]: a plugin's tags on the conversation whose tool
//! call it serves, and the conversations of a workspace that carry one of its tags
//! ([`crate::plugin::conversation_tags`]).
//!
//! **While the turn runs** the loop owns the conversation's record (it saves its header at its
//! steps), so a change is not written here: it is judged against the tags as saved plus the
//! changes still pending, and handed to the loop ([`RunSignals::change_tags`]), as an auto title
//! is. The loop puts the pending changes in its record when the plugin's call ends, then saves and
//! publishes the header with the call's result, as `papote.tag` does ([`super::tools`]); a save
//! made before (a nested run's) carries them too ([`super::run::Run::sync_tags`]); what is left
//! when the loop is done saving is saved by [`Engine::settle_tags`]. **Otherwise** (a plugin that
//! asks after its call ended) the change is saved and published here, the conversation held.
//!
//! As built (2026-12-10): a change made during a call is in the store once the call has ended,
//! so a `conversation.find` made during that same call does not see it yet.

use super::signal::RunSignals;
use super::{Engine, EngineError};
use crate::conversation::Conversation;
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::plugin::conversation_tags::{
    FIND_MAX, FoundConversation, PluginConversations, TagChange, TagOp, TagRefusal, apply_ops,
    changed_by, ops_of, plugin_tag,
};
use crate::plugin::names::PluginId;
use crate::store::ChangeSet;
use async_trait::async_trait;

fn unavailable(e: impl std::fmt::Display) -> TagRefusal {
    TagRefusal::Unavailable(e.to_string())
}

/// The conversations of `all` that carry `tag`, newest first, at most [`FIND_MAX`].
pub(super) fn newest_tagged(mut all: Vec<Conversation>, tag: &str) -> Vec<FoundConversation> {
    all.retain(|c| c.tags.iter().any(|t| t == tag));
    all.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| b.id.as_str().cmp(a.id.as_str()))
    });
    all.into_iter()
        .take(FIND_MAX)
        .map(|c| FoundConversation {
            id: c.id,
            title: c.title,
        })
        .collect()
}

impl Engine {
    /// Conversation `id` as saved, when it is in `ws`; [`TagRefusal::NoCaller`] otherwise (gone,
    /// or another workspace's).
    async fn tagged_conversation(
        &self,
        ws: &WorkspaceSlug,
        id: &ConversationId,
    ) -> Result<Conversation, TagRefusal> {
        match self
            .ports
            .store
            .conversation(id)
            .await
            .map_err(unavailable)?
        {
            Some(conv) if conv.workspace.as_ref() == Some(ws) => Ok(conv),
            _ => Err(TagRefusal::NoCaller),
        }
    }

    /// Applies `change`, made by `plugin`, to conversation `id` in `ws`: its tags after. Handed
    /// to the loop that drives a turn there, else saved here (module doc).
    pub async fn plugin_change_tags(
        &self,
        ws: &WorkspaceSlug,
        id: &ConversationId,
        plugin: &PluginId,
        change: &TagChange,
    ) -> Result<Vec<String>, TagRefusal> {
        let ops = ops_of(plugin, change)?;
        loop {
            let signals = match self.hold_when_free(id, None).await {
                Ok(_hold) => return self.save_plugin_tags(ws, id, &ops).await,
                Err(Some(signals)) => signals,
                Err(None) => return Err(unavailable(super::shutdown::STOPPING)),
            };
            let conv = self.tagged_conversation(ws, id).await?;
            let judged = signals.change_tags(|pending| {
                let mut now = conv.tags.clone();
                apply_ops(&mut now, pending);
                let after = changed_by(&now, &ops)?;
                pending.extend(ops.iter().cloned());
                Ok(after)
            });
            if let Some(answer) = judged {
                return answer;
            }
            // The loop is done saving: once it let go, the conversation is held here.
            signals.ended.wait().await;
        }
    }

    /// Saves and publishes `ops` on conversation `id` in `ws`, which the caller holds.
    async fn save_plugin_tags(
        &self,
        ws: &WorkspaceSlug,
        id: &ConversationId,
        ops: &[TagOp],
    ) -> Result<Vec<String>, TagRefusal> {
        let mut conv = self.tagged_conversation(ws, id).await?;
        let after = changed_by(&conv.tags, ops)?;
        if after == conv.tags {
            return Ok(after);
        }
        conv.tags.clone_from(&after);
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await
        .map_err(unavailable)?;
        self.publish_conversation(&conv);
        Ok(after)
    }

    /// Called by the loop, still holding the conversation, once it is done saving: closes the
    /// slot and saves the tag changes its saves did not carry.
    pub(super) async fn settle_tags(
        &self,
        signals: &RunSignals,
        id: &ConversationId,
    ) -> Result<(), EngineError> {
        let ops = signals.close_tags();
        if ops.is_empty() {
            return Ok(());
        }
        // Gone: deleted meanwhile.
        let Some(mut conv) = self.ports.store.conversation(id).await? else {
            return Ok(());
        };
        let before = conv.tags.clone();
        apply_ops(&mut conv.tags, &ops);
        if conv.tags == before {
            return Ok(());
        }
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&conv);
        Ok(())
    }

    /// The conversations of `ws` that carry `plugin`'s tag `bare`, newest first.
    pub async fn plugin_find_tagged(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        bare: &str,
    ) -> Result<Vec<FoundConversation>, TagRefusal> {
        let tag = plugin_tag(plugin, bare)?;
        let all = self
            .ports
            .store
            .conversations(ws)
            .await
            .map_err(unavailable)?;
        Ok(newest_tagged(all, &tag))
    }
}

#[async_trait]
impl PluginConversations for Engine {
    async fn workspace_name(&self, ws: &WorkspaceSlug) -> Option<String> {
        self.ports
            .store
            .workspace(ws)
            .await
            .ok()
            .flatten()
            .map(|w| w.name)
    }

    async fn change_tags(
        &self,
        ws: &WorkspaceSlug,
        conversation: &ConversationId,
        plugin: &PluginId,
        change: &TagChange,
    ) -> Result<Vec<String>, TagRefusal> {
        self.plugin_change_tags(ws, conversation, plugin, change)
            .await
    }

    async fn find_tagged(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        bare: &str,
    ) -> Result<Vec<FoundConversation>, TagRefusal> {
        self.plugin_find_tagged(ws, plugin, bare).await
    }

    async fn propose(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        proposal: &crate::plugin::plugin_asks::Proposal,
    ) -> Result<ConversationId, crate::plugin::plugin_asks::AskRefusal> {
        let conv = self.propose_conversation(ws, plugin, proposal).await?;
        Ok(conv.id)
    }

    async fn notify(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        note: &crate::plugin::plugin_asks::PluginNote,
    ) -> Result<(), crate::plugin::plugin_asks::AskRefusal> {
        self.plugin_notify(ws, plugin, note).await
    }
}
