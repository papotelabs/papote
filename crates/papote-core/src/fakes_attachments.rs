//! The attachments of [`super::MemoryStore`].

use super::{MemoryStore, lock};
use crate::attachment::file::{FileStaging, StagingError, is_plain_relative};
use crate::attachment::{
    Attachment, AttachmentStore, AttachmentTie, FileAttachment, FileAttachmentInfo,
};
use crate::ids::{AttachmentId, ConversationId, MessageId};
use crate::show_file::{FolderFiles, FolderReadError};
use crate::store::StoreError;
use crate::time::Timestamp;
use async_trait::async_trait;
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

/// The attachments kept: images with their bytes, files by their record alone.
#[derive(Debug, Default)]
pub(super) struct Attachments {
    images: BTreeMap<AttachmentId, (Attachment, Vec<u8>)>,
    files: BTreeMap<AttachmentId, FileAttachment>,
    faults: BTreeMap<AttachmentId, BytesFault>,
}

/// How reading an attachment's bytes goes wrong, for the tests of what the engine does then.
#[derive(Debug, Clone, Copy)]
pub enum BytesFault {
    /// The read fails with a backend error.
    Fail,
    /// The read works, then the attachment is gone, as if removed right after.
    VanishAfter,
}

impl Attachments {
    /// The conversation and message of attachment `id`, image or file.
    fn owner(&self, id: &AttachmentId) -> Option<(&ConversationId, Option<&MessageId>)> {
        self.images
            .get(id)
            .map(|(a, _)| (&a.conversation, a.message.as_ref()))
            .or_else(|| {
                self.files
                    .get(id)
                    .map(|f| (&f.conversation, f.message.as_ref()))
            })
    }

    /// Unties every attachment of the messages `removed`, then ties every one of `ties`; or
    /// does neither: refused when a tie names no unsent attachment of its conversation (one
    /// of a message removed counts as unsent), as the SQLite store does.
    pub(super) fn tie(
        &mut self,
        removed: &[MessageId],
        ties: &[AttachmentTie],
    ) -> Result<(), StoreError> {
        let free_after = |m: Option<&MessageId>| m.is_none_or(|m| removed.contains(m));
        for tie in ties {
            let free = self
                .owner(&tie.attachment)
                .is_some_and(|(c, m)| c == &tie.conversation && free_after(m));
            if !free {
                return Err(StoreError::Backend(format!(
                    "attachment {} is not an unsent attachment of {}",
                    tie.attachment, tie.conversation
                )));
            }
        }
        let untie = |m: &mut Option<MessageId>| {
            if m.as_ref().is_some_and(|m| removed.contains(m)) {
                *m = None;
            }
        };
        self.images
            .values_mut()
            .for_each(|(a, _)| untie(&mut a.message));
        self.files.values_mut().for_each(|f| untie(&mut f.message));
        for tie in ties {
            let message = Some(tie.message.clone());
            if let Some((a, _)) = self.images.get_mut(&tie.attachment) {
                a.message = message;
            } else if let Some(f) = self.files.get_mut(&tie.attachment) {
                f.message = message;
            }
        }
        Ok(())
    }

    /// Drops a conversation's attachments.
    pub(super) fn purge_conversation(&mut self, id: &ConversationId) {
        self.images.retain(|_, (a, _)| &a.conversation != id);
        self.files.retain(|_, f| &f.conversation != id);
    }
}

impl MemoryStore {
    /// Loses an attachment and its bytes behind the engine's back, as a damaged database
    /// would: for the tests of what a model gets for an image gone.
    pub fn lose_attachment(&self, id: &AttachmentId) {
        let mut t = lock(&self.tables);
        t.attachments.images.remove(id);
        t.attachments.files.remove(id);
    }

    /// Makes the reads of the bytes of `id` go wrong as `fault` says.
    pub fn fault_bytes(&self, id: &AttachmentId, fault: BytesFault) {
        lock(&self.tables)
            .attachments
            .faults
            .insert(id.clone(), fault);
    }
}

/// A staging folder in memory, and what it placed: for the tests of attached files.
#[derive(Debug, Default)]
pub struct MemoryFileStaging {
    staged: std::sync::Mutex<BTreeMap<AttachmentId, Vec<u8>>>,
    placed: std::sync::Mutex<Vec<(std::path::PathBuf, String, Vec<u8>)>>,
}

impl MemoryFileStaging {
    /// The bytes staged for `id`.
    pub fn staged_bytes(&self, id: &AttachmentId) -> Option<Vec<u8>> {
        lock(&self.staged).get(id).cloned()
    }

    /// Stages `bytes` for `id` behind the engine's back, as a file a crash left behind.
    pub fn leave(&self, id: AttachmentId, bytes: Vec<u8>) {
        lock(&self.staged).insert(id, bytes);
    }

    /// Every placement: the folder, the relative path and the bytes, in order.
    pub fn placed(&self) -> Vec<(std::path::PathBuf, String, Vec<u8>)> {
        lock(&self.placed).clone()
    }
}

#[async_trait]
impl FileStaging for MemoryFileStaging {
    async fn create(&self, id: &AttachmentId) -> Result<(), StagingError> {
        lock(&self.staged).insert(id.clone(), Vec::new());
        Ok(())
    }

    async fn append(
        &self,
        id: &AttachmentId,
        offset: u64,
        bytes: Vec<u8>,
    ) -> Result<u64, StagingError> {
        let mut staged = lock(&self.staged);
        let Some(have) = staged.get_mut(id) else {
            return Err(StagingError::Io(format!("nothing staged for {id}")));
        };
        let received = have.len() as u64;
        if offset != received {
            return Err(StagingError::WrongOffset { offset, received });
        }
        have.extend(bytes);
        Ok(have.len() as u64)
    }

    async fn len(&self, id: &AttachmentId) -> Result<Option<u64>, StagingError> {
        Ok(lock(&self.staged).get(id).map(|b| b.len() as u64))
    }

    async fn remove(&self, id: &AttachmentId) -> Result<(), StagingError> {
        lock(&self.staged).remove(id);
        Ok(())
    }

    async fn place(
        &self,
        id: &AttachmentId,
        folder: &std::path::Path,
        relative: &str,
    ) -> Result<bool, StagingError> {
        if !is_plain_relative(relative) {
            return Err(StagingError::Outside(relative.to_owned()));
        }
        let Some(bytes) = lock(&self.staged).remove(id) else {
            return Ok(false);
        };
        lock(&self.placed).push((folder.to_path_buf(), relative.to_owned(), bytes));
        Ok(true)
    }

    async fn read(
        &self,
        id: &AttachmentId,
        offset: u64,
        max: usize,
    ) -> Result<Option<Vec<u8>>, StagingError> {
        Ok(lock(&self.staged).get(id).map(|bytes| {
            let from = usize::try_from(offset).map_or(bytes.len(), |o| o.min(bytes.len()));
            let to = from.saturating_add(max).min(bytes.len());
            bytes[from..to].to_vec()
        }))
    }

    async fn staged(&self) -> Result<Vec<AttachmentId>, StagingError> {
        Ok(lock(&self.staged).keys().cloned().collect())
    }
}

/// What a [`MemoryFolderFiles`] holds at a path.
#[derive(Debug, Clone)]
enum Entry {
    File(Vec<u8>),
    Folder,
    /// A link that leaves the folder.
    Outside,
}

/// The working folder's files in memory, by relative path, for the tests of
/// `papote.show_file`; whatever the folder asked, the same files answer.
#[derive(Debug, Default)]
pub struct MemoryFolderFiles {
    entries: std::sync::Mutex<BTreeMap<String, Entry>>,
}

impl MemoryFolderFiles {
    /// A file at `relative`.
    pub fn put(&self, relative: &str, bytes: &[u8]) {
        lock(&self.entries).insert(relative.to_owned(), Entry::File(bytes.to_vec()));
    }

    /// A folder at `relative`.
    pub fn put_folder(&self, relative: &str) {
        lock(&self.entries).insert(relative.to_owned(), Entry::Folder);
    }

    /// A link at `relative` that resolves outside the folder.
    pub fn put_outside(&self, relative: &str) {
        lock(&self.entries).insert(relative.to_owned(), Entry::Outside);
    }
}

#[async_trait]
impl FolderFiles for MemoryFolderFiles {
    async fn read(
        &self,
        _folder: &std::path::Path,
        relative: &str,
        max_bytes: u64,
    ) -> Result<Vec<u8>, FolderReadError> {
        match lock(&self.entries).get(relative) {
            None => Err(FolderReadError::Missing),
            Some(Entry::Folder) => Err(FolderReadError::NotAFile),
            Some(Entry::Outside) => Err(FolderReadError::Outside),
            Some(Entry::File(bytes)) if bytes.len() as u64 > max_bytes => {
                Err(FolderReadError::TooBig {
                    size: bytes.len() as u64,
                    max: max_bytes,
                })
            }
            Some(Entry::File(bytes)) => Ok(bytes.clone()),
        }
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
            .images
            .insert(attachment.info.id.clone(), (attachment, bytes));
        self.commits.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    async fn attachment(&self, id: &AttachmentId) -> Result<Option<Attachment>, StoreError> {
        Ok(lock(&self.tables)
            .attachments
            .images
            .get(id)
            .map(|(a, _)| a.clone()))
    }

    async fn attachment_bytes(&self, id: &AttachmentId) -> Result<Option<Vec<u8>>, StoreError> {
        let mut t = lock(&self.tables);
        let fault = t.attachments.faults.get(id).copied();
        if let Some(BytesFault::Fail) = fault {
            return Err(StoreError::Backend(format!("cannot read attachment {id}")));
        }
        let bytes = t.attachments.images.get(id).map(|(_, b)| b.clone());
        if let Some(BytesFault::VanishAfter) = fault {
            t.attachments.images.remove(id);
        }
        Ok(bytes)
    }

    async fn add_file_attachment(&self, attachment: FileAttachment) -> Result<(), StoreError> {
        let mut t = lock(&self.tables);
        let FileAttachmentInfo { id, .. } = &attachment.info;
        if t.attachments.images.contains_key(id) || t.attachments.files.contains_key(id) {
            return Err(StoreError::Backend(format!("attachment {id} exists")));
        }
        t.attachments.files.insert(id.clone(), attachment);
        self.commits.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    async fn file_attachment(
        &self,
        id: &AttachmentId,
    ) -> Result<Option<FileAttachment>, StoreError> {
        Ok(lock(&self.tables).attachments.files.get(id).cloned())
    }

    async fn file_attachments(
        &self,
        conversation: &ConversationId,
    ) -> Result<Vec<FileAttachment>, StoreError> {
        Ok(lock(&self.tables)
            .attachments
            .files
            .values()
            .filter(|f| &f.conversation == conversation)
            .cloned()
            .collect())
    }

    async fn remove_unsent_attachment(&self, id: &AttachmentId) -> Result<bool, StoreError> {
        let mut t = lock(&self.tables);
        let unsent = t
            .attachments
            .owner(id)
            .is_some_and(|(_, message)| message.is_none());
        if unsent {
            t.attachments.images.remove(id);
            t.attachments.files.remove(id);
        }
        Ok(unsent)
    }

    async fn purge_unsent_attachments(&self, before: Timestamp) -> Result<usize, StoreError> {
        let mut t = lock(&self.tables);
        let a = &mut t.attachments;
        let len = a.images.len() + a.files.len();
        a.images
            .retain(|_, (i, _)| i.message.is_some() || i.created_at >= before);
        a.files
            .retain(|_, f| f.message.is_some() || f.created_at >= before);
        Ok(len - a.images.len() - a.files.len())
    }
}
