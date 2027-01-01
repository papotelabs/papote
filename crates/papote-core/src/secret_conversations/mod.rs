//! Secret conversations: conversations that live in memory only.
//!
//! [`SecretConversations`] wraps the real [`Store`]. A conversation whose header says
//! [`Conversation::secret`] is kept in memory beside the persisted ones: its header, messages,
//! turns, cards and ratings are never given to the wrapped store, so they reach neither the
//! database, nor its search index, nor any snapshot, and they are gone when the server stops.
//! Every read finds them here first: the lists merge both sides, and a lookup by id goes where
//! the conversation is. The wrapper is the only place that decides: the engine saves a secret
//! conversation through the same [`Store::commit`] as any other.
//!
//! A secret conversation holds no attachment (the store refuses it), keeps no instruction text
//! ([`crate::prompt_texts`]) and is never found by [`Store::search_conversations`], which asks
//! the index of the wrapped store alone. Deleting it ([`Store::mark_deleted`]) purges it at once:
//! there is nothing to undo.

mod tables;

use crate::agent_default::AgentDefault;
use crate::attachment::file::FileAttachment;
use crate::attachment::{Attachment, AttachmentStore};
use crate::card::Card;
use crate::conversation::{Conversation, Turn, TurnStatus, Workspace};
use crate::conversation_search::{ConversationSearchAnswer, SearchQuery};
use crate::feedback::Feedback;
use crate::ids::{AttachmentId, CardId, ConversationId, RunId, WorkspaceSlug};
use crate::message::Message;
use crate::plugin::added::PluginGrant;
use crate::presets::{PresetChange, PresetId, PresetRows};
use crate::prompt_texts::PromptTextStore;
use crate::store::{ChangeSet, DeletedConversation, Store, StoreError};
use crate::time::Timestamp;
use async_trait::async_trait;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use tables::Tables;

/// Why a secret conversation takes no attachment.
const NO_ATTACHMENTS: &str = "a secret conversation keeps no attachment: it is held in memory only";

/// A [`Store`] that keeps secret conversations in memory and gives everything else to `inner`.
pub struct SecretConversations {
    inner: Arc<dyn Store>,
    tables: Mutex<Tables>,
}

impl SecretConversations {
    /// A store over `inner`, with no secret conversation yet.
    pub fn new(inner: Arc<dyn Store>) -> Self {
        Self {
            inner,
            tables: Mutex::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Tables> {
        // A panic while the lock was held leaves whole records: keep going with them.
        self.tables
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// How many secret conversations are held.
    pub fn held(&self) -> usize {
        self.lock().conversations.len()
    }

    /// Splits `changes` into what the secret conversations hold and what goes to `inner`.
    fn split(&self, changes: ChangeSet) -> Result<(ChangeSet, ChangeSet), StoreError> {
        let tables = self.lock();
        let new_secret: Vec<ConversationId> = changes
            .conversations
            .iter()
            .filter(|c| c.secret)
            .map(|c| c.id.clone())
            .collect();
        let secret = |id: &ConversationId| tables.holds(id) || new_secret.contains(id);
        if changes
            .attachments
            .iter()
            .any(|tie| secret(&tie.conversation))
        {
            return Err(StoreError::Backend(NO_ATTACHMENTS.into()));
        }
        let mut kept = ChangeSet::default();
        let mut rest = ChangeSet::default();
        // Puts `$item` in `$field` of the side conversation `$id` goes to. A wiped secret
        // conversation's late write goes nowhere: never to `inner`.
        macro_rules! put {
            ($field:ident, $id:expr, $item:expr) => {
                if tables.is_wiped($id) {
                } else if secret($id) {
                    kept.$field.push($item);
                } else {
                    rest.$field.push($item);
                }
            };
        }
        for c in changes.conversations {
            put!(conversations, &c.id, c);
        }
        for (conv, m) in changes.messages_removed {
            put!(messages_removed, &conv, (conv.clone(), m));
        }
        for m in changes.messages {
            put!(messages, &m.conversation_id, m);
        }
        for t in changes.turns {
            put!(turns, &t.conversation_id, t);
        }
        for k in changes.cards {
            put!(cards, &k.conversation_id, k);
        }
        for f in changes.feedback {
            put!(feedback, &f.conversation_id, f);
        }
        for (conv, target) in changes.feedback_removed {
            put!(feedback_removed, &conv, (conv.clone(), target));
        }
        for (id, items) in changes.conversation_meta {
            put!(conversation_meta, &id, (id.clone(), items));
        }
        rest.workspaces = changes.workspaces;
        rest.attachments = changes.attachments;
        // Written only for the messages that name them, which are not secret ones.
        rest.prompt_texts = changes.prompt_texts;
        Ok((kept, rest))
    }
}

/// Oldest first, as the stores on disk list.
fn oldest_first(mut list: Vec<Conversation>) -> Vec<Conversation> {
    list.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
    list
}

#[async_trait]
impl Store for SecretConversations {
    fn is_secret(&self, id: &ConversationId) -> bool {
        self.lock().holds(id)
    }

    async fn workspace(&self, slug: &WorkspaceSlug) -> Result<Option<Workspace>, StoreError> {
        self.inner.workspace(slug).await
    }
    async fn workspaces(&self) -> Result<Vec<Workspace>, StoreError> {
        self.inner.workspaces().await
    }
    async fn insert_workspace(&self, workspace: &Workspace) -> Result<bool, StoreError> {
        self.inner.insert_workspace(workspace).await
    }
    async fn delete_workspace(
        &self,
        slug: &WorkspaceSlug,
        at: Timestamp,
    ) -> Result<Option<Vec<Conversation>>, StoreError> {
        let Some(mut moved) = self.inner.delete_workspace(slug, at).await? else {
            return Ok(None);
        };
        let mut tables = self.lock();
        for conv in tables.conversations.values_mut() {
            if conv.workspace.as_ref() == Some(slug) {
                conv.workspace = None;
                conv.updated_at = at;
                if conv.automation.is_none() {
                    moved.push(conv.clone());
                }
            }
        }
        Ok(Some(oldest_first(moved)))
    }
    async fn conversation(&self, id: &ConversationId) -> Result<Option<Conversation>, StoreError> {
        if let Some(conv) = self.lock().conversations.get(id) {
            return Ok(Some(conv.clone()));
        }
        self.inner.conversation(id).await
    }
    async fn conversations(&self, slug: &WorkspaceSlug) -> Result<Vec<Conversation>, StoreError> {
        let mut list = self.inner.conversations(slug).await?;
        let tables = self.lock();
        list.extend(
            tables
                .conversations
                .values()
                .filter(|c| c.workspace.as_ref() == Some(slug) && c.automation.is_none())
                .cloned(),
        );
        Ok(oldest_first(list))
    }
    async fn all_conversations(&self) -> Result<Vec<Conversation>, StoreError> {
        let mut list = self.inner.all_conversations().await?;
        let tables = self.lock();
        list.extend(
            tables
                .conversations
                .values()
                .filter(|c| c.automation.is_none())
                .cloned(),
        );
        Ok(oldest_first(list))
    }
    async fn search_conversations(
        &self,
        slug: &WorkspaceSlug,
        query: &SearchQuery,
        limit: u32,
    ) -> Result<ConversationSearchAnswer, StoreError> {
        // The index is the wrapped store's: a secret conversation is never in it.
        self.inner.search_conversations(slug, query, limit).await
    }
    async fn mark_deleted(&self, id: &ConversationId, at: Timestamp) -> Result<(), StoreError> {
        let dropped = {
            let mut tables = self.lock();
            let held = tables.holds(id);
            // Nothing to undo: it is dropped for good.
            tables.remove(id);
            held
        };
        if dropped {
            return Ok(());
        }
        self.inner.mark_deleted(id, at).await
    }
    async fn unmark_deleted(
        &self,
        id: &ConversationId,
    ) -> Result<Option<Conversation>, StoreError> {
        self.inner.unmark_deleted(id).await
    }
    async fn deleted_conversations(&self) -> Result<Vec<DeletedConversation>, StoreError> {
        self.inner.deleted_conversations().await
    }
    async fn purge_conversation(&self, id: &ConversationId) -> Result<(), StoreError> {
        let held = {
            let mut tables = self.lock();
            let held = tables.holds(id);
            tables.remove(id);
            held
        };
        if held {
            return Ok(());
        }
        self.inner.purge_conversation(id).await
    }
    async fn messages(&self, id: &ConversationId) -> Result<Vec<Message>, StoreError> {
        {
            let tables = self.lock();
            if tables.holds(id) {
                return Ok(tables
                    .messages
                    .values()
                    .filter(|m| &m.conversation_id == id)
                    .cloned()
                    .collect());
            }
        }
        self.inner.messages(id).await
    }
    async fn cards(&self, id: &ConversationId) -> Result<Vec<Card>, StoreError> {
        {
            let tables = self.lock();
            if tables.holds(id) {
                return Ok(tables
                    .cards
                    .values()
                    .filter(|k| &k.conversation_id == id)
                    .cloned()
                    .collect());
            }
        }
        self.inner.cards(id).await
    }
    async fn feedback(&self, id: &ConversationId) -> Result<Vec<Feedback>, StoreError> {
        {
            let tables = self.lock();
            if tables.holds(id) {
                return Ok(tables
                    .feedback
                    .iter()
                    .filter(|((c, _), _)| c == id)
                    .map(|(_, f)| f.clone())
                    .collect());
            }
        }
        self.inner.feedback(id).await
    }
    async fn card(&self, id: &CardId) -> Result<Option<Card>, StoreError> {
        if let Some(card) = self.lock().cards.get(id) {
            return Ok(Some(card.clone()));
        }
        self.inner.card(id).await
    }
    async fn turn(&self, id: &RunId) -> Result<Option<Turn>, StoreError> {
        if let Some(turn) = self.lock().turns.get(id) {
            return Ok(Some(turn.clone()));
        }
        self.inner.turn(id).await
    }
    async fn turns(&self, id: &ConversationId) -> Result<Vec<Turn>, StoreError> {
        {
            let tables = self.lock();
            if tables.holds(id) {
                return Ok(tables
                    .turns
                    .values()
                    .filter(|t| &t.conversation_id == id)
                    .cloned()
                    .collect());
            }
        }
        self.inner.turns(id).await
    }
    async fn turns_with_status(&self, status: TurnStatus) -> Result<Vec<Turn>, StoreError> {
        let mut turns = self.inner.turns_with_status(status).await?;
        let tables = self.lock();
        turns.extend(
            tables
                .turns
                .values()
                .filter(|t| t.status == status)
                .cloned(),
        );
        // Oldest first, as the stores on disk list (run ids sort by creation time).
        turns.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(turns)
    }
    async fn open_turn(&self, id: &ConversationId) -> Result<Option<Turn>, StoreError> {
        {
            let tables = self.lock();
            if tables.holds(id) {
                return Ok(tables
                    .turns
                    .values()
                    .filter(|t| &t.conversation_id == id)
                    .filter(|t| matches!(t.status, TurnStatus::Running | TurnStatus::Waiting))
                    .max_by(|a, b| a.id.cmp(&b.id))
                    .cloned());
            }
        }
        self.inner.open_turn(id).await
    }
    async fn commit(&self, changes: ChangeSet) -> Result<(), StoreError> {
        let (kept, rest) = self.split(changes)?;
        if !rest.is_empty() {
            self.inner.commit(rest).await?;
        }
        if !kept.is_empty() {
            self.lock().apply(kept);
        }
        Ok(())
    }
    async fn added_plugins(&self, slug: &WorkspaceSlug) -> Result<Vec<PluginGrant>, StoreError> {
        self.inner.added_plugins(slug).await
    }
    async fn set_added_plugins(
        &self,
        slug: &WorkspaceSlug,
        added: Vec<PluginGrant>,
    ) -> Result<(), StoreError> {
        self.inner.set_added_plugins(slug, added).await
    }
    async fn agent_defaults(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<BTreeMap<String, AgentDefault>, StoreError> {
        self.inner.agent_defaults(slug).await
    }
    async fn set_agent_default(
        &self,
        slug: &WorkspaceSlug,
        agent: &str,
        default: Option<AgentDefault>,
    ) -> Result<(), StoreError> {
        self.inner.set_agent_default(slug, agent, default).await
    }
    async fn general_agent_default(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<Option<AgentDefault>, StoreError> {
        self.inner.general_agent_default(slug).await
    }
    async fn set_general_agent_default(
        &self,
        slug: &WorkspaceSlug,
        default: Option<AgentDefault>,
    ) -> Result<(), StoreError> {
        self.inner.set_general_agent_default(slug, default).await
    }
    async fn prepared_presets(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<BTreeMap<PresetId, PresetChange>, StoreError> {
        self.inner.prepared_presets(slug).await
    }
    async fn change_prepared_presets(
        &self,
        slug: &WorkspaceSlug,
        rows: PresetRows,
    ) -> Result<Vec<PresetId>, StoreError> {
        self.inner.change_prepared_presets(slug, rows).await
    }
}

#[async_trait]
impl AttachmentStore for SecretConversations {
    async fn add_attachment(
        &self,
        attachment: Attachment,
        bytes: Vec<u8>,
    ) -> Result<(), StoreError> {
        if self.is_secret(&attachment.conversation) {
            return Err(StoreError::Backend(NO_ATTACHMENTS.into()));
        }
        self.inner.add_attachment(attachment, bytes).await
    }
    async fn attachment(&self, id: &AttachmentId) -> Result<Option<Attachment>, StoreError> {
        self.inner.attachment(id).await
    }
    async fn attachment_bytes(&self, id: &AttachmentId) -> Result<Option<Vec<u8>>, StoreError> {
        self.inner.attachment_bytes(id).await
    }
    async fn add_file_attachment(&self, attachment: FileAttachment) -> Result<(), StoreError> {
        if self.is_secret(&attachment.conversation) {
            return Err(StoreError::Backend(NO_ATTACHMENTS.into()));
        }
        self.inner.add_file_attachment(attachment).await
    }
    async fn file_attachment(
        &self,
        id: &AttachmentId,
    ) -> Result<Option<FileAttachment>, StoreError> {
        self.inner.file_attachment(id).await
    }
    async fn file_attachments(
        &self,
        conversation: &ConversationId,
    ) -> Result<Vec<FileAttachment>, StoreError> {
        if self.is_secret(conversation) {
            return Ok(Vec::new());
        }
        self.inner.file_attachments(conversation).await
    }
    async fn remove_unsent_attachment(&self, id: &AttachmentId) -> Result<bool, StoreError> {
        self.inner.remove_unsent_attachment(id).await
    }
    async fn purge_unsent_attachments(&self, before: Timestamp) -> Result<usize, StoreError> {
        self.inner.purge_unsent_attachments(before).await
    }
}

#[async_trait]
impl PromptTextStore for SecretConversations {
    async fn prompt_text(
        &self,
        conversation: &ConversationId,
        fingerprint: &str,
    ) -> Result<Option<String>, StoreError> {
        if self.is_secret(conversation) {
            // No instruction text of a secret conversation is kept.
            return Ok(None);
        }
        self.inner.prompt_text(conversation, fingerprint).await
    }
}

#[cfg(test)]
mod tests;
