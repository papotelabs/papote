//! A store over [`MemoryStore`] that holds, fails or detaches the save that reads one queued
//! message, and holds one read of a conversation's messages: the moments a
//! `papote.send_message` wait may look at while another future reads its message
//! ([`super::send_message_wait_reads`]). A detached save lands when the test says, as the
//! SQLite store's does once begun, even after the future that awaited it was dropped.

use super::{World, asking_default, config, world};
use crate::agent_default::AgentDefault;
use crate::attachment::{Attachment, AttachmentStore, FileAttachment};
use crate::card::Card;
use crate::conversation::{Conversation, Turn, TurnStatus, Workspace};
use crate::engine::signal::Flag;
use crate::engine::{Engine, Ports};
use crate::fakes::{CountingIds, MemoryStore};
use crate::feedback::Feedback;
use crate::ids::{AttachmentId, CardId, ConversationId, MessageId, RunId, WorkspaceSlug};
use crate::message::Message;
use crate::plugin::added::PluginGrant;
use crate::presets::{PresetChange, PresetId, PresetRows};
use crate::prompt_texts::PromptTextStore;
use crate::providers::Providers;
use crate::store::{ChangeSet, DeletedConversation, Store, StoreError};
use crate::time::Timestamp;
use async_trait::async_trait;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Where a held future stops: the test waits until it is `reached`, then `release`s it.
#[derive(Default)]
pub(super) struct Stop {
    pub reached: Flag,
    pub release: Flag,
}

impl Stop {
    async fn stop(&self) {
        self.reached.raise();
        self.release.wait().await;
    }
}

/// The gated store: [`MemoryStore`] but for what the test arms.
#[derive(Default)]
pub(super) struct GatedStore {
    pub inner: Arc<MemoryStore>,
    /// The queued message whose reading is held or failed.
    watched: Mutex<Option<MessageId>>,
    /// Watch the saves of plugins' items on conversations instead ([`GatedStore::watch_meta`]).
    meta: AtomicBool,
    /// Hold the next save that reads it: before the inner commit, then after it.
    hold: AtomicBool,
    /// Fail the next save that reads it, saving nothing.
    fail: AtomicBool,
    /// Keep the next save that reads it for [`GatedStore::land`], as the SQLite store's own
    /// thread does: dropping the future that awaits it does not stop it.
    detach: AtomicBool,
    /// The kept save, not landed yet.
    kept: Mutex<Option<ChangeSet>>,
    /// Hold the next read of a conversation's messages, before it reads.
    hold_messages: AtomicBool,
    /// Fail the next save of a message of this conversation, saving nothing.
    fail_messages_of: Mutex<Option<ConversationId>>,
    pub before: Stop,
    pub after: Stop,
    pub messages_read: Stop,
}

impl GatedStore {
    /// A gated store over `inner`, nothing armed.
    pub(super) fn over(inner: &Arc<MemoryStore>) -> Arc<Self> {
        Arc::new(GatedStore {
            inner: inner.clone(),
            ..Default::default()
        })
    }

    /// Holds the next save that reads `m`, at [`GatedStore::before`] then [`GatedStore::after`].
    pub fn hold_reading(&self, m: &MessageId) {
        *self.watched.lock().unwrap() = Some(m.clone());
        self.hold.store(true, Ordering::SeqCst);
    }

    /// Fails the next save that reads `m`, once.
    pub fn fail_reading(&self, m: &MessageId) {
        *self.watched.lock().unwrap() = Some(m.clone());
        self.fail.store(true, Ordering::SeqCst);
    }

    /// Keeps the next save that reads `m` and holds its future at [`GatedStore::before`] for
    /// good: the save lands only on [`GatedStore::land`], whether or not its future is dropped.
    pub fn detach_reading(&self, m: &MessageId) {
        *self.watched.lock().unwrap() = Some(m.clone());
        self.detach.store(true, Ordering::SeqCst);
    }

    /// Lands the kept save ([`GatedStore::detach_reading`]).
    pub async fn land(&self) {
        let kept = self.kept.lock().unwrap().take().unwrap();
        self.inner.commit(kept).await.unwrap();
    }

    /// Fails the next save holding a message of `conv`, once.
    pub fn fail_saving_messages_of(&self, conv: &ConversationId) {
        *self.fail_messages_of.lock().unwrap() = Some(conv.clone());
    }

    /// Holds the next read of a conversation's messages at [`GatedStore::messages_read`].
    pub fn hold_messages(&self) {
        self.hold_messages.store(true, Ordering::SeqCst);
    }

    /// Watches the next save of a plugin's items on a conversation instead of a reading: held
    /// (`detach` false) or kept for [`GatedStore::land`] (`detach` true), as above.
    pub fn watch_meta(&self, detach: bool) {
        self.meta.store(true, Ordering::SeqCst);
        let armed = if detach { &self.detach } else { &self.hold };
        armed.store(true, Ordering::SeqCst);
    }

    fn reads_watched(&self, changes: &ChangeSet) -> bool {
        if self.meta.load(Ordering::SeqCst) && !changes.conversation_meta.is_empty() {
            return true;
        }
        let watched = self.watched.lock().unwrap().clone();
        watched.is_some_and(|m| changes.messages_removed.iter().any(|(_, r)| r == &m))
    }
}

/// [`world`] whose engine saves through a [`GatedStore`] over the world's store.
pub(super) fn gated_world() -> (World, Arc<GatedStore>) {
    let mut w = world();
    let gated = GatedStore::over(&w.store);
    w.engine = gated_engine(&w, gated.clone());
    (w, gated)
}

/// An engine that saves through `gated` (over the world's store), with the world's other ports,
/// as [`world`]'s engine is made.
pub(super) fn gated_engine(w: &World, gated: Arc<GatedStore>) -> Engine {
    Engine::new(
        Ports {
            store: gated,
            providers: Providers::new(w.provider.clone(), "fake-model").into(),
            plugins: w.plugins.clone(),
            clock: w.clock.clone(),
            ids: w.ids.clone(),
            sink: w.sink.clone(),
        },
        config(),
    )
    .with_levels(asking_default())
    .with_notifications(Arc::new(crate::notification::Notifications::new(
        Arc::new(crate::notification::fake::MemoryNotificationStore::default()),
        w.sink.clone(),
        w.clock.clone(),
        Arc::new(CountingIds::default()),
    )))
}

#[async_trait]
impl Store for GatedStore {
    async fn commit(&self, changes: ChangeSet) -> Result<(), StoreError> {
        let of = |c: &mut ConversationId| changes.messages.iter().any(|m| m.conversation_id == *c);
        if self.fail_messages_of.lock().unwrap().take_if(of).is_some() {
            return Err(StoreError::Backend("saving: failing on purpose".into()));
        }
        let reads = self.reads_watched(&changes);
        if reads && self.fail.swap(false, Ordering::SeqCst) {
            return Err(StoreError::Backend("reading: failing on purpose".into()));
        }
        if reads && self.detach.swap(false, Ordering::SeqCst) {
            *self.kept.lock().unwrap() = Some(changes);
            // Never released: the test drops this future, the save lands apart.
            self.before.stop().await;
            return Ok(());
        }
        if reads && self.hold.swap(false, Ordering::SeqCst) {
            self.before.stop().await;
            self.inner.commit(changes).await?;
            self.after.stop().await;
            return Ok(());
        }
        self.inner.commit(changes).await
    }
    async fn messages(&self, id: &ConversationId) -> Result<Vec<Message>, StoreError> {
        if self.hold_messages.swap(false, Ordering::SeqCst) {
            self.messages_read.stop().await;
        }
        self.inner.messages(id).await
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
        self.inner.delete_workspace(slug, at).await
    }
    async fn conversation(&self, id: &ConversationId) -> Result<Option<Conversation>, StoreError> {
        self.inner.conversation(id).await
    }
    async fn conversations(&self, slug: &WorkspaceSlug) -> Result<Vec<Conversation>, StoreError> {
        self.inner.conversations(slug).await
    }
    async fn all_conversations(&self) -> Result<Vec<Conversation>, StoreError> {
        self.inner.all_conversations().await
    }
    async fn mark_deleted(&self, id: &ConversationId, at: Timestamp) -> Result<(), StoreError> {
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
        self.inner.purge_conversation(id).await
    }
    async fn cards(&self, id: &ConversationId) -> Result<Vec<Card>, StoreError> {
        self.inner.cards(id).await
    }
    async fn feedback(&self, id: &ConversationId) -> Result<Vec<Feedback>, StoreError> {
        self.inner.feedback(id).await
    }
    async fn card(&self, id: &CardId) -> Result<Option<Card>, StoreError> {
        self.inner.card(id).await
    }
    async fn turn(&self, id: &RunId) -> Result<Option<Turn>, StoreError> {
        self.inner.turn(id).await
    }
    async fn turns(&self, id: &ConversationId) -> Result<Vec<Turn>, StoreError> {
        self.inner.turns(id).await
    }
    async fn turns_with_status(&self, status: TurnStatus) -> Result<Vec<Turn>, StoreError> {
        self.inner.turns_with_status(status).await
    }
    async fn open_turn(&self, id: &ConversationId) -> Result<Option<Turn>, StoreError> {
        self.inner.open_turn(id).await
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
impl AttachmentStore for GatedStore {
    async fn add_attachment(
        &self,
        attachment: Attachment,
        bytes: Vec<u8>,
    ) -> Result<(), StoreError> {
        self.inner.add_attachment(attachment, bytes).await
    }
    async fn attachment(&self, id: &AttachmentId) -> Result<Option<Attachment>, StoreError> {
        self.inner.attachment(id).await
    }
    async fn attachment_bytes(&self, id: &AttachmentId) -> Result<Option<Vec<u8>>, StoreError> {
        self.inner.attachment_bytes(id).await
    }
    async fn add_file_attachment(&self, attachment: FileAttachment) -> Result<(), StoreError> {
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
impl PromptTextStore for GatedStore {
    async fn prompt_text(
        &self,
        conversation: &ConversationId,
        fingerprint: &str,
    ) -> Result<Option<String>, StoreError> {
        self.inner.prompt_text(conversation, fingerprint).await
    }
}
