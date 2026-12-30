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
//! An agent's `papote.tag` naming another conversation of its workspace takes the same path
//! ([`Engine::change_tags_of`], [`super::tag_tools`]).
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
        self.change_tags_of(ws, id, &ops, |now| {
            changed_by(now, &ops).map(|after| (after.clone(), after))
        })
        .await
    }

    /// Applies `ops` to conversation `id` in `ws`, from outside its own turn (a plugin's
    /// `conversation.tags.set`, another conversation's `papote.tag`): `judge` gives the tags
    /// after `ops` on its tags now, and the answer, or refuses. Handed to the loop that drives
    /// a turn there, judged against the tags as saved plus the changes pending; else saved and
    /// published here, the conversation held (module doc). [`TagRefusal::NoCaller`] for a
    /// conversation that is gone or not in `ws`.
    pub(super) async fn change_tags_of<R>(
        &self,
        ws: &WorkspaceSlug,
        id: &ConversationId,
        ops: &[TagOp],
        judge: impl Fn(&[String]) -> Result<(Vec<String>, R), TagRefusal>,
    ) -> Result<R, TagRefusal> {
        loop {
            let signals = match self.hold_when_free(id, None).await {
                Ok(_hold) => return self.save_tags_held(ws, id, &judge).await,
                Err(Some(signals)) => signals,
                Err(None) => return Err(unavailable(super::shutdown::STOPPING)),
            };
            let conv = self.tagged_conversation(ws, id).await?;
            let judged = signals.change_tags(|pending| {
                let mut now = conv.tags.clone();
                apply_ops(&mut now, pending);
                let (_, answer) = judge(&now)?;
                pending.extend(ops.iter().cloned());
                Ok(answer)
            });
            if let Some(answer) = judged {
                return answer;
            }
            // The loop is done saving: once it let go, the conversation is held here.
            signals.ended.wait().await;
        }
    }

    /// Saves and publishes the tags `judge` gives conversation `id` in `ws`, which the caller
    /// holds; nothing is saved when they are the same.
    async fn save_tags_held<R>(
        &self,
        ws: &WorkspaceSlug,
        id: &ConversationId,
        judge: impl Fn(&[String]) -> Result<(Vec<String>, R), TagRefusal>,
    ) -> Result<R, TagRefusal> {
        let mut conv = self.tagged_conversation(ws, id).await?;
        let (after, answer) = judge(&conv.tags)?;
        if after == conv.tags {
            return Ok(answer);
        }
        conv.tags = after;
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await
        .map_err(unavailable)?;
        self.publish_conversation(&conv);
        Ok(answer)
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

    async fn list_conversations(
        &self,
        ws: &WorkspaceSlug,
        query: &crate::plugin::conversation_list::ConversationQuery,
    ) -> Result<crate::plugin::conversation_list::ConversationList, TagRefusal> {
        self.plugin_list_conversations(ws, query).await
    }

    async fn conversation_workspace(
        &self,
        conversation: &ConversationId,
    ) -> Result<Option<Option<WorkspaceSlug>>, TagRefusal> {
        let stored = self.ports.store.conversation(conversation).await;
        Ok(stored.map_err(unavailable)?.map(|c| c.workspace))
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

    async fn change_meta(
        &self,
        ws: &WorkspaceSlug,
        conversation: &ConversationId,
        plugin: &PluginId,
        change: &crate::conversation_meta::MetaChange,
        owned: bool,
    ) -> Result<Vec<crate::conversation_meta::MetaItem>, crate::conversation_meta::MetaRefusal>
    {
        self.plugin_change_meta(ws, conversation, plugin, change, owned)
            .await
    }

    async fn list_meta(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        query: &crate::conversation_meta::ListParams,
    ) -> Result<Vec<crate::conversation_meta::ListedItem>, crate::conversation_meta::MetaRefusal>
    {
        self.plugin_list_meta(ws, plugin, query).await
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
