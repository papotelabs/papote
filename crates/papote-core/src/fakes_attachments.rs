//! The attachments of [`super::MemoryStore`].

use super::{MemoryStore, lock};
use crate::attachment::{Attachment, AttachmentStore, AttachmentTie};
use crate::ids::{AttachmentId, ConversationId, MessageId};
use crate::store::StoreError;
use crate::time::Timestamp;
use async_trait::async_trait;
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

/// The attachments kept, with their bytes.
#[derive(Debug, Default)]
pub(super) struct Attachments(BTreeMap<AttachmentId, (Attachment, Vec<u8>)>);

impl Attachments {
    /// Unties every attachment of the messages `removed`, then ties every one of `ties`; or
    /// does neither: refused when a tie names no unsent attachment of its conversation (one
    /// of a message removed counts as unsent), as the SQLite store does.
    pub(super) fn tie(
        &mut self,
        removed: &[MessageId],
        ties: &[AttachmentTie],
    ) -> Result<(), StoreError> {
        let free_after = |a: &Attachment| a.message.as_ref().is_none_or(|m| removed.contains(m));
        for tie in ties {
            let free = self
                .0
                .get(&tie.attachment)
                .is_some_and(|(a, _)| a.conversation == tie.conversation && free_after(a));
            if !free {
                return Err(StoreError::Backend(format!(
                    "attachment {} is not an unsent attachment of {}",
                    tie.attachment, tie.conversation
                )));
            }
        }
        for (a, _) in self.0.values_mut() {
            if a.message.as_ref().is_some_and(|m| removed.contains(m)) {
                a.message = None;
            }
        }
        for tie in ties {
            if let Some((a, _)) = self.0.get_mut(&tie.attachment) {
                a.message = Some(tie.message.clone());
            }
        }
        Ok(())
    }

    /// Drops a conversation's attachments.
    pub(super) fn purge_conversation(&mut self, id: &ConversationId) {
        self.0.retain(|_, (a, _)| &a.conversation != id);
    }
}

impl MemoryStore {
    /// Loses an attachment and its bytes behind the engine's back, as a damaged database
    /// would: for the tests of what a model gets for an image gone.
    pub fn lose_attachment(&self, id: &AttachmentId) {
        lock(&self.tables).attachments.0.remove(id);
    }
}

#[async_trait]
impl AttachmentStore for MemoryStore {
    async fn add_attachment(
        &self,
        attachment: Attachment,
        bytes: Vec<u8>,
    ) -> Result<(), StoreError> {
        let mut t = lock(&self.tables);
        t.attachments
            .0
            .insert(attachment.info.id.clone(), (attachment, bytes));
        self.commits.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    async fn attachment(&self, id: &AttachmentId) -> Result<Option<Attachment>, StoreError> {
        Ok(lock(&self.tables)
            .attachments
            .0
            .get(id)
            .map(|(a, _)| a.clone()))
    }

    async fn attachment_bytes(&self, id: &AttachmentId) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(lock(&self.tables)
            .attachments
            .0
            .get(id)
            .map(|(_, b)| b.clone()))
    }

    async fn remove_unsent_attachment(&self, id: &AttachmentId) -> Result<bool, StoreError> {
        let mut t = lock(&self.tables);
        let unsent = t
            .attachments
            .0
            .get(id)
            .is_some_and(|(a, _)| a.message.is_none());
        if unsent {
            t.attachments.0.remove(id);
        }
        Ok(unsent)
    }

    async fn purge_unsent_attachments(&self, before: Timestamp) -> Result<usize, StoreError> {
        let mut t = lock(&self.tables);
        let len = t.attachments.0.len();
        t.attachments
            .0
            .retain(|_, (a, _)| a.message.is_some() || a.created_at >= before);
        Ok(len - t.attachments.0.len())
    }
}
