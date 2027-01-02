//! The engine's side of a plugin's items on conversations ([`crate::conversation_meta`]):
//! setting and removing the plugin's own, and listing them across the workspace.
//!
//! The items are not part of what the loop saves with its header (the store keeps them apart,
//! [`ChangeSet::conversation_meta`]), so a change is written at once, even while a turn runs,
//! and never waits for the loop as a tag does. One change is made at a time, so two plugins'
//! requests cannot overwrite each other's list. Only the items are published afterwards, never
//! the header they were read with ([`Engine::publish_meta`]), and every header the loop
//! publishes from then on carries them, though it loaded its own before
//! ([`Engine::overlay_meta`]).

use super::Engine;
use crate::conversation::Conversation;
use crate::conversation_meta::{
    ListParams, ListedItem, MetaChange, MetaItem, MetaRefusal, changed_by, owns,
};
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::path;
use crate::plugin::names::PluginId;
use crate::store::ChangeSet;
use crate::view::{PatchOp, Topic};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

/// The data behind `m`, whether or not a holder panicked: the map is only ever replaced whole.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn unavailable(e: impl std::fmt::Display) -> MetaRefusal {
    MetaRefusal::Unavailable(e.to_string())
}

/// What serialises the changes and remembers the items last written, for the headers the loop
/// publishes from a copy it loaded earlier.
#[derive(Default)]
pub(super) struct MetaDesk {
    one_at_a_time: futures_util::lock::Mutex<()>,
    written: Mutex<HashMap<ConversationId, Vec<MetaItem>>>,
}

/// `items` of `plugin` alone.
fn of_plugin(items: &[MetaItem], plugin: &PluginId) -> Vec<MetaItem> {
    items
        .iter()
        .filter(|i| &i.plugin == plugin)
        .cloned()
        .collect()
}

impl Engine {
    /// `conversation` as saved, when it is in `ws`.
    async fn meta_conversation(
        &self,
        ws: &WorkspaceSlug,
        id: &ConversationId,
        refusal: MetaRefusal,
    ) -> Result<Conversation, MetaRefusal> {
        match self
            .ports
            .store
            .conversation(id)
            .await
            .map_err(unavailable)?
        {
            Some(conv) if conv.workspace.as_ref() == Some(ws) => Ok(conv),
            _ => Err(refusal),
        }
    }

    /// Applies `change`, made by `plugin`, to the items of conversation `id` in `ws`: the
    /// plugin's own items after. `owned`: the conversation is one the plugin named, not the one
    /// whose tool call it serves, so it must already carry an item of the plugin's
    /// ([`MetaRefusal::NotAttached`], also for a conversation gone or of another workspace).
    /// Saved, then published as the conversation's header; nothing is written when the items
    /// are the same.
    pub async fn plugin_change_meta(
        &self,
        ws: &WorkspaceSlug,
        id: &ConversationId,
        plugin: &PluginId,
        change: &MetaChange,
        owned: bool,
    ) -> Result<Vec<MetaItem>, MetaRefusal> {
        let _one = self.meta.one_at_a_time.lock().await;
        let gone = if owned {
            MetaRefusal::NotAttached
        } else {
            MetaRefusal::NoCaller
        };
        let conv = self.meta_conversation(ws, id, gone).await?;
        if owned && !owns(&conv.meta, plugin) {
            return Err(MetaRefusal::NotAttached);
        }
        let after = changed_by(&conv.meta, plugin, change)?;
        if after != conv.meta {
            self.commit(ChangeSet {
                conversation_meta: vec![(id.clone(), after.clone())],
                ..Default::default()
            })
            .await
            .map_err(unavailable)?;
        } else if !self.written_differs(id, &after) {
            return Ok(of_plugin(&after, plugin));
        }
        // Also when the store already held `after`: a save that landed after its request was
        // dropped (a plugin stopped) left the items remembered here, and shown, behind it.
        lock(&self.meta.written).insert(id.clone(), after.clone());
        self.publish_meta(&conv, &after);
        Ok(of_plugin(&after, plugin))
    }

    /// Whether the items remembered for `id` are not `saved`, the store's.
    fn written_differs(&self, id: &ConversationId, saved: &[MetaItem]) -> bool {
        lock(&self.meta.written)
            .get(id)
            .is_some_and(|items| items != saved)
    }

    /// Publishes only the items of `conv`, on the topics its header goes to. Not the header
    /// read before the change: a newer one may have been published meanwhile (the loop's, at a
    /// turn's end), which it would overwrite. A deletion waits for the change
    /// ([`Engine::meta_quiet`]), so its `null` always comes after these patches.
    fn publish_meta(&self, conv: &Conversation, items: &[MetaItem]) {
        self.ports.sink.publish(
            &Topic::Conversation(conv.id.clone()),
            vec![PatchOp::set(path!["conversation", "meta"], &items)],
        );
        if conv.automation.is_some() {
            return;
        }
        let key = conv.id.to_string();
        let in_list = || PatchOp::set(path!["conversations", key.as_str(), "meta"], &items);
        self.ports
            .sink
            .publish(&Topic::Conversations, vec![in_list()]);
        if let Some(slug) = &conv.workspace {
            self.ports
                .sink
                .publish(&Topic::Workspace(slug.clone()), vec![in_list()]);
        }
    }

    /// Waits for the change of items in progress, if any, and holds the next one off until
    /// dropped: a conversation's deletion holds it, so no change publishes its items into a
    /// list after the deletion's `null` there. A change never waits on a conversation's hold,
    /// so taking this under one cannot deadlock.
    pub(super) async fn meta_quiet(&self) -> futures_util::lock::MutexGuard<'_, ()> {
        self.meta.one_at_a_time.lock().await
    }

    /// The plugin's own items across the conversations of `ws`, in the order of the list
    /// (oldest conversation first), filtered by `query`. A conversation pending deletion or an
    /// automation's hidden run is in no list, so none of its items is.
    pub async fn plugin_list_meta(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        query: &ListParams,
    ) -> Result<Vec<ListedItem>, MetaRefusal> {
        let all = self
            .ports
            .store
            .conversations(ws)
            .await
            .map_err(unavailable)?;
        let wanted = |i: &MetaItem| {
            &i.plugin == plugin
                && query.kind.as_ref().is_none_or(|k| k == &i.kind)
                && query
                    .state
                    .as_ref()
                    .is_none_or(|s| i.state.as_ref() == Some(s))
        };
        Ok(all
            .into_iter()
            .flat_map(|c| {
                let id = c.id;
                c.meta
                    .into_iter()
                    .filter(wanted)
                    .map(move |item| ListedItem {
                        conversation: id.clone(),
                        item,
                    })
                    .collect::<Vec<_>>()
            })
            .collect())
    }

    /// `conv` as it is published: with the items last written here when a header the loop loaded
    /// before them would say otherwise. `None`: `conv` is right as it is.
    pub(super) fn overlay_meta(&self, conv: &Conversation) -> Option<Conversation> {
        let written = lock(&self.meta.written);
        let items = written.get(&conv.id)?;
        (items != &conv.meta).then(|| Conversation {
            meta: items.clone(),
            ..conv.clone()
        })
    }
}
