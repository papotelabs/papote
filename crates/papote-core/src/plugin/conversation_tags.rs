//! A plugin's tags on conversations (wiki: Plugin runtime › Protocol, `conversation.*`): a
//! plugin labels the conversation whose tool call it is serving, in a namespace of its own, and
//! finds the conversations of its workspace that carry one of its labels (a GitHub plugin linking
//! conversations to issues).
//!
//! - **The namespace.** A plugin names a bare tag (`issue-12`); it is kept on the conversation
//!   as `<plugin id>:<tag>` (`github-links:issue-12`). The bare tag is normalised as
//!   `papote.tag` normalises ([`normalize_tag`]: trimmed, lower case, each run of white space one
//!   `-`) and must then be 1 to [`TAG_MAX`] characters. A plugin id never holds `:`, so a plugin
//!   only ever adds or removes tags that start with its own id and a colon: never the person's,
//!   an agent's, nor another plugin's.
//! - **The cap.** A conversation has at most [`TAGS_MAX`] tags, whoever set them: a change that
//!   would leave more is refused whole ([`TagRefusal::TooMany`]), nothing changed.
//! - **Who.** The conversation is the one whose `tools/call` the plugin serves when it asks, as
//!   the host knows it from its own table of callers; never one the params name.
//!
//! The core answers through [`PluginConversations`], which the engine implements; the host
//! checks who calls and logs each change.

use crate::conversation_meta::{
    ListParams as MetaListParams, ListedItem, MetaChange, MetaItem, MetaRefusal,
};
use crate::housekeeping::{TAG_MAX, TAGS_MAX, normalize_tag};
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::plugin::conversation_list::{ConversationList, ConversationQuery};
use crate::plugin::names::PluginId;
use crate::plugin::plugin_asks::{AskRefusal, PluginNote, Proposal};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The prefix of the `conversation.*` requests a plugin sends the core.
pub const CONVERSATION_PREFIX: &str = "conversation.";
/// Adds and removes tags of the calling conversation: `{ add?, remove? }` → `{ tags }`.
pub const TAGS_SET: &str = "conversation.tags.set";
/// The conversations of the workspace that carry one of the plugin's tags: `{ tag }` →
/// `{ conversations: [{ id, title }] }`.
pub const FIND: &str = "conversation.find";
/// Most conversations [`FIND`] answers, newest first.
pub const FIND_MAX: usize = 200;

/// Why a `conversation.*` request was not done.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TagRefusal {
    /// The params are not the request's (`-32602`).
    #[error("{0}")]
    Invalid(String),
    /// Not asked while serving a conversation's tool call: a view's handler call, a timer, an
    /// id that is not a tool call in flight (`-32001`).
    #[error(
        "no conversation is calling: conversation.tags.set is answered only while the plugin \
         serves a conversation's tool call"
    )]
    NoCaller,
    /// The change would leave the conversation more than [`TAGS_MAX`] tags (`-32001`).
    #[error(
        "the conversation can have at most {TAGS_MAX} tags and has {now}: these adds would pass \
         that, so nothing was changed"
    )]
    TooMany {
        /// How many it has now.
        now: usize,
    },
    /// The core could not do it (the conversation gone, the store failing, the server stopping)
    /// (`-32001`).
    #[error("{0}")]
    Unavailable(String),
}

impl TagRefusal {
    /// Whether it is the params' fault: answered `-32602` rather than `-32001`.
    pub fn is_invalid(&self) -> bool {
        matches!(self, Self::Invalid(_))
    }
}

/// The params of [`TAGS_SET`]: bare tags, in the plugin's namespace.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TagChange {
    /// Tags to add, after the removals, in order; one already there is skipped.
    #[serde(default)]
    pub add: Vec<String>,
    /// Tags to remove; one not there is ignored.
    #[serde(default)]
    pub remove: Vec<String>,
}

impl TagChange {
    /// Reads `params` (`null` is no change).
    pub fn parse(params: &Value) -> Result<Self, TagRefusal> {
        if params.is_null() {
            return Ok(Self::default());
        }
        serde_json::from_value(params.clone())
            .map_err(|e| TagRefusal::Invalid(format!("{TAGS_SET}: invalid params: {e}")))
    }
}

/// The bare `tag` of [`FIND`]'s params `{ tag }`.
pub fn find_param(params: &Value) -> Result<String, TagRefusal> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Find {
        tag: String,
    }
    serde_json::from_value::<Find>(params.clone())
        .map(|f| f.tag)
        .map_err(|e| TagRefusal::Invalid(format!("{FIND}: invalid params: {e}")))
}

/// `bare` as `plugin` keeps it: `<plugin id>:<normalised tag>`. Refused when the normalised tag
/// is empty or longer than [`TAG_MAX`] characters.
pub fn plugin_tag(plugin: &PluginId, bare: &str) -> Result<String, TagRefusal> {
    let tag = normalize_tag(bare);
    if tag.is_empty() || tag.chars().count() > TAG_MAX {
        return Err(TagRefusal::Invalid(format!(
            "a tag must be 1 to {TAG_MAX} characters: {bare:?}"
        )));
    }
    Ok(format!("{plugin}:{tag}"))
}

/// One change of a conversation's tags, in the stored form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagOp {
    /// Adds the tag, unless it is there.
    Add(String),
    /// Removes the tag, if it is there.
    Remove(String),
}

/// `change` made by `plugin`, as changes in its namespace: the removals, then the adds.
pub fn ops_of(plugin: &PluginId, change: &TagChange) -> Result<Vec<TagOp>, TagRefusal> {
    let removes = change
        .remove
        .iter()
        .map(|t| plugin_tag(plugin, t).map(TagOp::Remove));
    let adds = change
        .add
        .iter()
        .map(|t| plugin_tag(plugin, t).map(TagOp::Add));
    removes.chain(adds).collect()
}

/// Applies `ops` to `tags`, an add past [`TAGS_MAX`] left out: for changes accepted against the
/// tags then, put on a list that changed since (an agent's `papote.tag` meanwhile).
pub fn apply_ops(tags: &mut Vec<String>, ops: &[TagOp]) {
    for op in ops {
        match op {
            TagOp::Remove(tag) => tags.retain(|t| t != tag),
            TagOp::Add(tag) if !tags.contains(tag) && tags.len() < TAGS_MAX => {
                tags.push(tag.clone());
            }
            TagOp::Add(_) => {}
        }
    }
}

/// `tags` after `ops`, or [`TagRefusal::TooMany`] when they would leave more than [`TAGS_MAX`].
pub fn changed_by(tags: &[String], ops: &[TagOp]) -> Result<Vec<String>, TagRefusal> {
    let mut after = tags.to_vec();
    for op in ops {
        match op {
            TagOp::Remove(tag) => after.retain(|t| t != tag),
            TagOp::Add(tag) if !after.contains(tag) => after.push(tag.clone()),
            TagOp::Add(_) => {}
        }
    }
    if after.len() > TAGS_MAX && after.len() > tags.len() {
        return Err(TagRefusal::TooMany { now: tags.len() });
    }
    Ok(after)
}

/// A conversation [`FIND`] answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundConversation {
    /// Its id: the plugin links it as `conversation:<id>`.
    pub id: ConversationId,
    /// Its title now, `""` when it has none.
    pub title: String,
}

/// What the host asks the core for a plugin: its workspace's name, and the `conversation.*`
/// requests. The engine implements it; the server binds it to the host.
#[async_trait]
pub trait PluginConversations: Send + Sync {
    /// The name of workspace `ws`, `None` when unknown.
    async fn workspace_name(&self, ws: &WorkspaceSlug) -> Option<String>;

    /// Applies `change`, made by `plugin`, to `conversation` in `ws` ([`ops_of`],
    /// [`changed_by`]); its tags after. A conversation not in `ws` is [`TagRefusal::NoCaller`].
    async fn change_tags(
        &self,
        ws: &WorkspaceSlug,
        conversation: &ConversationId,
        plugin: &PluginId,
        change: &TagChange,
    ) -> Result<Vec<String>, TagRefusal>;

    /// The conversations of `ws` that carry `plugin`'s tag `bare` ([`plugin_tag`]), newest
    /// first, at most [`FIND_MAX`].
    async fn find_tagged(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        bare: &str,
    ) -> Result<Vec<FoundConversation>, TagRefusal>;

    /// `conversation.list` for a plugin of `ws` ([`crate::plugin::conversation_list`]): the
    /// conversations of `ws` alone, never their content. The host has checked the plugin's
    /// `conversations.read` grant. The default lists nothing.
    async fn list_conversations(
        &self,
        ws: &WorkspaceSlug,
        query: &ConversationQuery,
    ) -> Result<ConversationList, TagRefusal> {
        let _ = (ws, query);
        Err(TagRefusal::Unavailable(
            "this Papote lists no conversations for plugins".into(),
        ))
    }

    /// The workspace `conversation` belongs to as stored now: `None` when it does not exist,
    /// `Some(None)` for one outside any workspace. The host decides by it which agents' pages a
    /// workspace's Browser view may name ([`crate::plugin::browser::of_workspace`]), at each
    /// request, so a runner restarted still knows them. The default knows no conversation.
    async fn conversation_workspace(
        &self,
        conversation: &ConversationId,
    ) -> Result<Option<Option<WorkspaceSlug>>, TagRefusal> {
        let _ = conversation;
        Ok(None)
    }

    /// `conversation.propose` by `plugin` in `ws` ([`crate::plugin::plugin_asks`]): the new
    /// conversation's id, its task unsent. The default proposes nothing.
    async fn propose(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        proposal: &Proposal,
    ) -> Result<ConversationId, AskRefusal> {
        let _ = (ws, plugin, proposal);
        Err(AskRefusal::Unavailable(
            "this Papote proposes no conversations for plugins".into(),
        ))
    }

    /// `conversation.meta.set` and `.remove` by `plugin` in `ws` on conversation `conversation`
    /// ([`crate::conversation_meta`]): the plugin's own items after. `owned`: the conversation
    /// is one the plugin named, which must already carry one of its items. The host has checked
    /// who calls and the item's commands. The default changes nothing.
    async fn change_meta(
        &self,
        ws: &WorkspaceSlug,
        conversation: &ConversationId,
        plugin: &PluginId,
        change: &MetaChange,
        owned: bool,
    ) -> Result<Vec<MetaItem>, MetaRefusal> {
        let _ = (ws, conversation, plugin, change, owned);
        Err(MetaRefusal::Unavailable(
            "this Papote keeps no conversation items for plugins".into(),
        ))
    }

    /// `conversation.meta.list` by `plugin` in `ws`: its own items on the workspace's
    /// conversations. The default lists nothing.
    async fn list_meta(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        query: &MetaListParams,
    ) -> Result<Vec<ListedItem>, MetaRefusal> {
        let _ = (ws, plugin, query);
        Err(MetaRefusal::Unavailable(
            "this Papote keeps no conversation items for plugins".into(),
        ))
    }

    /// `notify` by `plugin` in `ws`: a bell entry of kind `notify`, signed with its name. The
    /// default tells nobody.
    async fn notify(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        note: &PluginNote,
    ) -> Result<(), AskRefusal> {
        let _ = (ws, plugin, note);
        Err(AskRefusal::Unavailable(
            "this Papote has no bell for plugins".into(),
        ))
    }
}

/// No conversations: what a host answers until the server binds the engine (tests, tools).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoConversations;

#[async_trait]
impl PluginConversations for NoConversations {
    async fn workspace_name(&self, _ws: &WorkspaceSlug) -> Option<String> {
        None
    }

    async fn change_tags(
        &self,
        _ws: &WorkspaceSlug,
        _conversation: &ConversationId,
        _plugin: &PluginId,
        _change: &TagChange,
    ) -> Result<Vec<String>, TagRefusal> {
        Err(TagRefusal::Unavailable(
            "this Papote keeps no conversations for plugins".into(),
        ))
    }

    async fn find_tagged(
        &self,
        _ws: &WorkspaceSlug,
        _plugin: &PluginId,
        _bare: &str,
    ) -> Result<Vec<FoundConversation>, TagRefusal> {
        Err(TagRefusal::Unavailable(
            "this Papote keeps no conversations for plugins".into(),
        ))
    }
}

#[cfg(test)]
#[path = "conversation_tags_tests.rs"]
mod tests;
