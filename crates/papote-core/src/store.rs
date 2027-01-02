//! The `Store` port: where workspaces, conversations, messages, turns and cards are kept.
//!
//! Writes go through [`Store::commit`], which applies a [`ChangeSet`] atomically, so a crash
//! leaves either the whole step saved or none of it.

use crate::agent_default::AgentDefault;
use crate::attachment::{AttachmentStore, AttachmentTie};
use crate::card::Card;
use crate::conversation::{Conversation, Turn, TurnStatus, Workspace};
use crate::conversation_meta::MetaItem;
use crate::conversation_search::{ConversationSearchAnswer, SearchQuery};
use crate::feedback::Feedback;
use crate::ids::{CardId, ConversationId, MessageId, RunId, WorkspaceSlug};
use crate::message::Message;
use crate::plugin::added::PluginGrant;
use crate::presets::{PresetChange, PresetId, PresetRows};
use crate::prompt_texts::{PromptText, PromptTextStore};
use crate::time::Timestamp;
use async_trait::async_trait;
use std::collections::BTreeMap;

/// The store failed. The text is for logs; it never holds a secret.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    /// The backend failed (disk, lock, SQL).
    #[error("store backend: {0}")]
    Backend(String),
    /// A saved record could not be read back.
    #[error("store record unreadable: {0}")]
    Corrupt(String),
}

/// Records to insert or replace together. Each record replaces the one with its id. A store
/// sets [`Conversation::message_count`] itself, from the messages it holds once the set is
/// written, on every header the set touches (by its header, one of its messages or a message
/// it deletes): the value a header carries in is ignored.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChangeSet {
    /// Workspaces.
    pub workspaces: Vec<Workspace>,
    /// Conversation headers.
    pub conversations: Vec<Conversation>,
    /// Messages to delete, by conversation and id; one that does not exist is ignored. Applied
    /// before `messages` (so one may be saved again under another id in the same set) and
    /// before `attachments`: an attachment tied to a deleted message becomes unsent again, and
    /// may be tied anew in the same set.
    pub messages_removed: Vec<(ConversationId, MessageId)>,
    /// Messages.
    pub messages: Vec<Message>,
    /// Turns.
    pub turns: Vec<Turn>,
    /// Cards.
    pub cards: Vec<Card>,
    /// Attachments to tie to the message sending them, written after the messages. The whole
    /// commit fails when one is not an unsent attachment of its conversation.
    pub attachments: Vec<AttachmentTie>,
    /// Ratings to insert, each replacing the one of its conversation and target.
    pub feedback: Vec<Feedback>,
    /// Ratings to delete, by conversation and target (`None`: the whole conversation); one
    /// that does not exist is ignored. Applied before `feedback`.
    pub feedback_removed: Vec<(ConversationId, Option<MessageId>)>,
    /// The exact texts of the instructions the calls of `messages` were given, each kept under
    /// its fingerprint ([`crate::prompt_texts`]). Written after `messages`; one already kept is
    /// left as it is, and one no message names is not written. A store drops a text itself,
    /// once no message names it any more.
    pub prompt_texts: Vec<PromptText>,
    /// The items plugins attached to conversations ([`crate::conversation_meta`]), whole: each
    /// replaces the list of its conversation (empty: none left); a conversation that does not
    /// exist is ignored. Written after `conversations`: a header's own [`Conversation::meta`] is
    /// ignored by the store, which keeps the list it has, so only this field changes it.
    pub conversation_meta: Vec<(ConversationId, Vec<MetaItem>)>,
}

impl ChangeSet {
    /// Whether there is nothing to write.
    pub fn is_empty(&self) -> bool {
        self.workspaces.is_empty()
            && self.conversations.is_empty()
            && self.messages_removed.is_empty()
            && self.messages.is_empty()
            && self.turns.is_empty()
            && self.cards.is_empty()
            && self.attachments.is_empty()
            && self.feedback.is_empty()
            && self.feedback_removed.is_empty()
            && self.prompt_texts.is_empty()
            && self.conversation_meta.is_empty()
    }
}

/// A conversation the person deleted that may still be restored: hidden, not yet purged.
#[derive(Debug, Clone, PartialEq)]
pub struct DeletedConversation {
    /// Its header as it was when deleted.
    pub conversation: Conversation,
    /// When it was deleted; the undo window runs from here.
    pub deleted_at: Timestamp,
}

/// Persistent storage. Implemented over SQLite in `papote-store-sqlite`; in memory in the fakes.
#[async_trait]
pub trait Store: AttachmentStore + PromptTextStore + Send + Sync {
    /// Whether `id` is a secret conversation, held in memory only
    /// ([`crate::secret_conversations`]): what anything that would write a record about it (the
    /// Activity log, the bell, a log line) asks first. `false` for a store that keeps none.
    fn is_secret(&self, _id: &ConversationId) -> bool {
        false
    }
    /// A workspace by slug.
    async fn workspace(&self, slug: &WorkspaceSlug) -> Result<Option<Workspace>, StoreError>;
    /// All workspaces, by slug.
    async fn workspaces(&self) -> Result<Vec<Workspace>, StoreError>;
    /// Saves a new workspace unless its slug is taken: `false`, and nothing written, when a
    /// workspace already has it. Never replaces one, so two creations racing for a slug
    /// cannot both win (`workspace.create`).
    async fn insert_workspace(&self, workspace: &Workspace) -> Result<bool, StoreError>;
    /// Deletes a workspace, in one transaction. Every conversation in it, those pending
    /// deletion included, moves to no workspace (`workspace` `null`, `updated_at` = `at`),
    /// kept whole; the workspace and every row kept for it go: its added plugins and their
    /// grants, its agents' defaults, and whatever else the store keeps per workspace (the
    /// core's grant, setting approvals, Activity). Nothing on disk outside the store is
    /// touched. Returns the headers moved that are not pending deletion, oldest first, or
    /// `None` when there is no such workspace (nothing changes).
    async fn delete_workspace(
        &self,
        slug: &WorkspaceSlug,
        at: Timestamp,
    ) -> Result<Option<Vec<Conversation>>, StoreError>;
    /// A conversation header by id; `None` for one pending deletion too
    /// ([`Store::mark_deleted`]), so every action on it finds nothing.
    async fn conversation(&self, id: &ConversationId) -> Result<Option<Conversation>, StoreError>;
    /// A workspace's conversations, oldest first, without those pending deletion and without
    /// the hidden runs of automations ([`Conversation::automation`]), which no list holds:
    /// [`Store::conversation`] alone reads one.
    async fn conversations(&self, slug: &WorkspaceSlug) -> Result<Vec<Conversation>, StoreError>;
    /// Every conversation, of every workspace and outside any, oldest first (the
    /// `conversations` topic), without those pending deletion and without the hidden runs of
    /// automations.
    async fn all_conversations(&self) -> Result<Vec<Conversation>, StoreError>;
    /// The conversations [`Store::conversations`] lists for `slug` that match `query`, by title
    /// or by the text of one message, ranked and cut to `limit` (read as 1 to 100), with how
    /// many match in all ([`crate::conversation_search`]). Reads only. The default reads every
    /// message of the workspace ([`crate::conversation_search::find`]), which suits a store in
    /// memory; a store on disk answers the same from an index.
    async fn search_conversations(
        &self,
        slug: &WorkspaceSlug,
        query: &SearchQuery,
        limit: u32,
    ) -> Result<ConversationSearchAnswer, StoreError> {
        let mut listed = Vec::new();
        for conversation in self.conversations(slug).await? {
            let messages = self.messages(&conversation.id).await?;
            listed.push((conversation, messages));
        }
        Ok(crate::conversation_search::find(&listed, query, limit))
    }
    /// Hides a conversation, pending deletion since `at`: the readers above no longer see it,
    /// nor does [`Store::turns_with_status`] see its turns; everything else is kept, so
    /// [`Store::unmark_deleted`] brings it back whole. A later [`Store::commit`] of its header
    /// keeps it hidden. Nothing happens for an unknown id.
    async fn mark_deleted(&self, id: &ConversationId, at: Timestamp) -> Result<(), StoreError>;
    /// Shows a conversation pending deletion again. Returns its header, or `None` when it was
    /// not pending deletion (unknown, purged, or never deleted).
    async fn unmark_deleted(&self, id: &ConversationId)
    -> Result<Option<Conversation>, StoreError>;
    /// Every conversation pending deletion, oldest deletion first.
    async fn deleted_conversations(&self) -> Result<Vec<DeletedConversation>, StoreError>;
    /// Removes a conversation for good, in one transaction: its header, messages, turns, cards
    /// and anything else the store keeps for it (saved command outputs, attachments, the bell's
    /// notifications about it), and the instruction texts only its messages named
    /// ([`crate::prompt_texts`]). Nothing happens for an unknown id.
    async fn purge_conversation(&self, id: &ConversationId) -> Result<(), StoreError>;
    /// A conversation's messages, oldest first.
    async fn messages(&self, id: &ConversationId) -> Result<Vec<Message>, StoreError>;
    /// A conversation's cards, oldest first.
    async fn cards(&self, id: &ConversationId) -> Result<Vec<Card>, StoreError>;
    /// A conversation's ratings of its reply messages and of itself, in no set order.
    async fn feedback(&self, id: &ConversationId) -> Result<Vec<Feedback>, StoreError>;
    /// A card by id.
    async fn card(&self, id: &CardId) -> Result<Option<Card>, StoreError>;
    /// A turn by id.
    async fn turn(&self, id: &RunId) -> Result<Option<Turn>, StoreError>;
    /// A conversation's turns, oldest first (its `conversation/<id>` snapshot).
    async fn turns(&self, id: &ConversationId) -> Result<Vec<Turn>, StoreError>;
    /// Every turn in a status, oldest first (used on start to find interrupted turns), but
    /// those of conversations pending deletion.
    async fn turns_with_status(&self, status: TurnStatus) -> Result<Vec<Turn>, StoreError>;
    /// The conversation's turn in progress: its latest turn that is `running` or `waiting` on a
    /// card, if any (what `conversation.stop` ends). One look at that conversation's turns.
    async fn open_turn(&self, id: &ConversationId) -> Result<Option<Turn>, StoreError>;
    /// Writes every record of `changes` in one transaction.
    async fn commit(&self, changes: ChangeSet) -> Result<(), StoreError>;
    /// The plugins added to a workspace, in the order they were added. None for a workspace
    /// with no record: nothing is added until the person adds it.
    async fn added_plugins(&self, slug: &WorkspaceSlug) -> Result<Vec<PluginGrant>, StoreError>;
    /// Replaces the plugins added to a workspace with `added`, in one transaction.
    async fn set_added_plugins(
        &self,
        slug: &WorkspaceSlug,
        added: Vec<PluginGrant>,
    ) -> Result<(), StoreError>;
    /// The agents' defaults in a workspace (Settings › Agents), by agent name. An agent with
    /// none set is absent.
    async fn agent_defaults(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<BTreeMap<String, AgentDefault>, StoreError>;
    /// Sets one agent's default in a workspace, replacing any; `None` removes it.
    async fn set_agent_default(
        &self,
        slug: &WorkspaceSlug,
        agent: &str,
        default: Option<AgentDefault>,
    ) -> Result<(), StoreError>;
    /// The workspace's general agent default (Settings › Agents): what every agent of it takes
    /// where nothing more specific sets it. `None` when none is set.
    async fn general_agent_default(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<Option<AgentDefault>, StoreError>;
    /// Sets the workspace's general agent default, replacing any; `None` removes it.
    async fn set_general_agent_default(
        &self,
        slug: &WorkspaceSlug,
        default: Option<AgentDefault>,
    ) -> Result<(), StoreError>;
    /// What the person set for the prepared-conversation presets of a workspace, by id.
    async fn prepared_presets(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<BTreeMap<PresetId, PresetChange>, StoreError>;
    /// Changes the presets of a workspace in one transaction (see [`PresetRows`]); answers
    /// the ids given to `rows.add`, in order.
    async fn change_prepared_presets(
        &self,
        slug: &WorkspaceSlug,
        rows: PresetRows,
    ) -> Result<Vec<PresetId>, StoreError>;
}
