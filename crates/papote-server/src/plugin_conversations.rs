//! The engine as the plugin host's answerer of `conversation.*` and of the workspace's name
//! ([`papote_plugin_host::Host::set_conversations`]). The host is made before the engine, which
//! holds it, so it is given this late binding, bound once the engine exists; held weakly, so
//! the two never keep each other alive. Unbound or gone, it answers as
//! [`NoConversations`] does.

use crate::plugin_asks_methods::check_folder;
use async_trait::async_trait;
use papote_core::conversation_meta::{
    ListParams as MetaListParams, ListedItem, MetaChange, MetaItem, MetaRefusal,
};
use papote_core::engine::Engine;
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::plugin::conversation_list::{ConversationList, ConversationQuery};
use papote_core::plugin::conversation_tags::{
    FoundConversation, NoConversations, PluginConversations, TagChange, TagRefusal,
};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::plugin_asks::{AskRefusal, PluginNote, Proposal};
use std::sync::{Arc, OnceLock, Weak};

/// The engine's sink watched for list changes, which the host tells the plugins' views.
#[path = "plugin_conversations_watch.rs"]
mod watch;
pub(crate) use watch::watched;

/// The engine, once bound.
#[derive(Default)]
pub(crate) struct LateConversations(OnceLock<Weak<Engine>>);

impl LateConversations {
    /// Binds `engine`; a second bind is ignored.
    pub(crate) fn bind(&self, engine: &Arc<Engine>) {
        let _ = self.0.set(Arc::downgrade(engine));
    }

    fn engine(&self) -> Option<Arc<Engine>> {
        self.0.get().and_then(Weak::upgrade)
    }
}

#[async_trait]
impl PluginConversations for LateConversations {
    async fn workspace_name(&self, ws: &WorkspaceSlug) -> Option<String> {
        self.engine()?.workspace_name(ws).await
    }

    async fn change_tags(
        &self,
        ws: &WorkspaceSlug,
        conversation: &ConversationId,
        plugin: &PluginId,
        change: &TagChange,
    ) -> Result<Vec<String>, TagRefusal> {
        match self.engine() {
            Some(engine) => engine.change_tags(ws, conversation, plugin, change).await,
            None => {
                NoConversations
                    .change_tags(ws, conversation, plugin, change)
                    .await
            }
        }
    }

    async fn find_tagged(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        bare: &str,
    ) -> Result<Vec<FoundConversation>, TagRefusal> {
        match self.engine() {
            Some(engine) => engine.find_tagged(ws, plugin, bare).await,
            None => NoConversations.find_tagged(ws, plugin, bare).await,
        }
    }

    async fn list_conversations(
        &self,
        ws: &WorkspaceSlug,
        query: &ConversationQuery,
    ) -> Result<ConversationList, TagRefusal> {
        match self.engine() {
            Some(engine) => engine.list_conversations(ws, query).await,
            None => NoConversations.list_conversations(ws, query).await,
        }
    }

    async fn change_meta(
        &self,
        ws: &WorkspaceSlug,
        conversation: &ConversationId,
        plugin: &PluginId,
        change: &MetaChange,
        owned: bool,
    ) -> Result<Vec<MetaItem>, MetaRefusal> {
        match self.engine() {
            Some(engine) => {
                engine
                    .change_meta(ws, conversation, plugin, change, owned)
                    .await
            }
            None => {
                NoConversations
                    .change_meta(ws, conversation, plugin, change, owned)
                    .await
            }
        }
    }

    async fn list_meta(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        query: &MetaListParams,
    ) -> Result<Vec<ListedItem>, MetaRefusal> {
        match self.engine() {
            Some(engine) => engine.list_meta(ws, plugin, query).await,
            None => NoConversations.list_meta(ws, plugin, query).await,
        }
    }

    async fn conversation_workspace(
        &self,
        conversation: &ConversationId,
    ) -> Result<Option<Option<WorkspaceSlug>>, TagRefusal> {
        match self.engine() {
            Some(engine) => engine.conversation_workspace(conversation).await,
            None => NoConversations.conversation_workspace(conversation).await,
        }
    }

    /// The engine's, once the folder named is seen to exist ([`check_folder`]).
    async fn propose(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        proposal: &Proposal,
    ) -> Result<ConversationId, AskRefusal> {
        let Some(engine) = self.engine() else {
            return NoConversations.propose(ws, plugin, proposal).await;
        };
        check_folder(proposal).await?;
        engine.propose(ws, plugin, proposal).await
    }

    async fn notify(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        note: &PluginNote,
    ) -> Result<(), AskRefusal> {
        match self.engine() {
            Some(engine) => engine.notify(ws, plugin, note).await,
            None => NoConversations.notify(ws, plugin, note).await,
        }
    }
}
