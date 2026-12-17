//! The files a person attaches to a message ([`crate::attachment::file`]): their upload in
//! parts into the staging folder, their place in the working folder once the model can read
//! them, and the sweep that keeps the staging folder from piling up. Like the images, none of
//! these holds the conversation: the send ties the files still unsent in its own commit.

use super::{Engine, EngineError};
use crate::attachment::file::{
    FILE_MAX_BYTES, FILE_PART_MAX_BYTES, FileStaging, StagingError, placed_path, safe_name,
    unique_name,
};
use crate::attachment::{FileAttachment, FileAttachmentInfo};
use crate::conversation::{Conversation, ConversationState};
use crate::ids::{AttachmentId, ConversationId};
use crate::message::{Block, Message};
use crate::not_found::NotFoundReason;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

/// Where a file's upload stands after a part (`attachment.addFilePart`'s result).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FileUpload {
    /// The bytes received so far: where the next part starts.
    pub received: u32,
    /// Whether all its bytes were received: only then may a send name it.
    pub complete: bool,
}

/// The names being given to files not yet saved, by conversation, so two uploads begun at once
/// never take the same name. In memory; a name leaves it once its record is saved.
pub(super) type NamesInFlight = std::sync::Mutex<Vec<(ConversationId, String)>>;

impl Engine {
    /// Stages attached files in `staging` (Papote's data folder) instead of refusing them.
    pub fn with_file_staging(mut self, staging: Arc<dyn FileStaging>) -> Self {
        self.file_staging = staging;
        self
    }

    /// Starts the upload of a file named `name` (as the person's system named it) of `size`
    /// bytes for the next message of `conv`, unsent; its parts follow
    /// ([`Engine::add_file_part`]). The name kept is made safe and unique in the conversation.
    /// `Invalid` over [`FILE_MAX_BYTES`], in a conversation with no folder to work in, or with
    /// no staging folder; `NotFound` for an unknown conversation; [`EngineError::Ended`] for an
    /// ended one.
    pub async fn add_file_attachment(
        &self,
        conv: &ConversationId,
        name: &str,
        size: u64,
    ) -> Result<FileAttachmentInfo, EngineError> {
        let size = u32::try_from(size)
            .ok()
            .filter(|s| *s <= FILE_MAX_BYTES)
            .ok_or_else(|| too_big(size))?;
        let conversation = self.conversation(conv).await?;
        if conversation.state == ConversationState::Ended {
            return Err(EngineError::Ended);
        }
        if self.working_folder_of(&conversation).await?.is_none() {
            return Err(EngineError::Invalid(
                "a file can be attached only in a workspace with a folder, where the agent \
                 reads it"
                    .into(),
            ));
        }
        let wanted = safe_name(name);
        let name = loop {
            let taken = self.names_taken(conv).await?;
            let name = self.reserve_name(conv, &wanted, &taken);
            // An upload that saved its record and released its name between the read above and
            // the reservation is seen by this second read: the name is then taken, so try again.
            let lowered = name.to_lowercase();
            let again = self.names_taken(conv).await;
            if matches!(&again, Ok(n) if !n.iter().any(|n| n.to_lowercase() == lowered)) {
                break name;
            }
            self.release_name(conv, &name);
            again?;
        };
        let saved = self.save_new_file(conv, &name, size).await;
        self.release_name(conv, &name);
        saved
    }

    /// The names of the files `conv` holds, sent or not.
    async fn names_taken(&self, conv: &ConversationId) -> Result<Vec<String>, EngineError> {
        Ok(self
            .ports
            .store
            .file_attachments(conv)
            .await?
            .into_iter()
            .map(|f| f.info.name)
            .collect())
    }

    /// The record and the empty staged file of a new upload: the staged file first, so a
    /// record never names bytes that cannot be received; a staged file left by a failure is
    /// swept at the next start.
    async fn save_new_file(
        &self,
        conv: &ConversationId,
        name: &str,
        size: u32,
    ) -> Result<FileAttachmentInfo, EngineError> {
        let info = FileAttachmentInfo {
            id: AttachmentId::generate(self.ports.ids.as_ref()),
            name: name.to_owned(),
            size,
            path: placed_path(conv, name),
        };
        self.file_staging
            .create(&info.id)
            .await
            .map_err(staging_error)?;
        let record = FileAttachment {
            info: info.clone(),
            conversation: conv.clone(),
            message: None,
            created_at: self.ports.clock.now(),
        };
        if let Err(e) = self.ports.store.add_file_attachment(record).await {
            let _ = self.file_staging.remove(&info.id).await;
            return Err(e.into());
        }
        Ok(info)
    }

    /// `name`, or the first of `name-2`… that neither `taken` nor an upload of `conv` begun
    /// meanwhile holds; held until [`Engine::release_name`].
    fn reserve_name(&self, conv: &ConversationId, name: &str, taken: &[String]) -> String {
        let mut flight = self.file_names.lock().unwrap_or_else(|p| p.into_inner());
        let busy = flight
            .iter()
            .filter(|(c, _)| c == conv)
            .map(|(_, n)| n.as_str());
        let name = unique_name(name, taken.iter().map(String::as_str).chain(busy));
        flight.push((conv.clone(), name.clone()));
        name
    }

    fn release_name(&self, conv: &ConversationId, name: &str) {
        let mut flight = self.file_names.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(i) = flight.iter().position(|(c, n)| c == conv && n == name) {
            flight.remove(i);
        }
    }

    /// Appends one part of an unsent file's bytes, at `offset` (the bytes received so far).
    /// `Invalid` for a part over [`FILE_PART_MAX_BYTES`], past the announced size, or at
    /// another offset; `NotFound` for an unknown file (or one of a conversation not shown);
    /// `Conflict` once a message holds it.
    pub async fn add_file_part(
        &self,
        id: &AttachmentId,
        offset: u64,
        bytes: Vec<u8>,
    ) -> Result<FileUpload, EngineError> {
        if bytes.len() > FILE_PART_MAX_BYTES {
            return Err(EngineError::Invalid(format!(
                "the part is {} bytes, over the limit of {FILE_PART_MAX_BYTES}",
                bytes.len()
            )));
        }
        let file = self.shown_file(id).await?;
        if file.message.is_some() {
            return Err(EngineError::Conflict(
                "the file is in a sent message; it can no longer change".into(),
            ));
        }
        let size = u64::from(file.info.size);
        if offset.saturating_add(bytes.len() as u64) > size {
            return Err(EngineError::Invalid(format!(
                "the part ends past the file's size of {size} bytes"
            )));
        }
        let received = self
            .file_staging
            .append(id, offset, bytes)
            .await
            .map_err(staging_error)?;
        Ok(FileUpload {
            received: u32::try_from(received).unwrap_or(u32::MAX),
            complete: received == size,
        })
    }

    /// Removes a file not yet sent, its record then its staged bytes. `Ok(false)` when `id`
    /// is no file (the caller tries the images).
    pub(super) async fn remove_file(&self, id: &AttachmentId) -> Result<bool, EngineError> {
        let Some(file) = self.ports.store.file_attachment(id).await? else {
            return Ok(false);
        };
        if self
            .ports
            .store
            .conversation(&file.conversation)
            .await?
            .is_none()
        {
            return Ok(false);
        }
        if file.message.is_some() || !self.ports.store.remove_unsent_attachment(id).await? {
            return Err(EngineError::Conflict(
                "the file is in a sent message; it stays with it".into(),
            ));
        }
        self.file_staging.remove(id).await.map_err(staging_error)?;
        Ok(true)
    }

    /// The `File` block of attachment `id` for a send in `conv`: `None` when `id` is no file;
    /// `Invalid` for one of another conversation, sent already, or still uploading.
    pub(super) async fn file_block(
        &self,
        conv: &ConversationId,
        id: &AttachmentId,
    ) -> Result<Option<Block>, EngineError> {
        let Some(file) = self.ports.store.file_attachment(id).await? else {
            return Ok(None);
        };
        if &file.conversation != conv {
            return Err(EngineError::Invalid(format!(
                "attachment {id} is not one of this conversation"
            )));
        }
        let name = &file.info.name;
        if file.message.is_some() {
            return Err(EngineError::Invalid(format!(
                "attachment {id} ({name}) was already sent"
            )));
        }
        let received = self.file_staging.len(id).await.map_err(staging_error)?;
        if received != Some(u64::from(file.info.size)) {
            return Err(EngineError::Invalid(format!(
                "attachment {id} ({name}) is still uploading"
            )));
        }
        Ok(Some(Block::file(&file.info)))
    }

    /// Places the files of `messages` still staged in `conv`'s working folder, where the
    /// model is told they are. Called as soon as the model may read them: at each turn's start
    /// once its folder is made, when a queued message is read or handed to an outside agent.
    /// One already placed is skipped. A failure is logged, not raised: the turn goes on, and
    /// the staged bytes are placed at the next turn's start.
    pub(super) async fn place_files(&self, conv: &Conversation, messages: &[Message]) {
        // Owned before the first await: the future stays `Send` for any lifetime.
        let files: Vec<(AttachmentId, String)> = messages
            .iter()
            .flat_map(|m| &m.blocks)
            .filter_map(|b| match b {
                Block::File {
                    attachment, path, ..
                } => Some((attachment.clone(), path.clone())),
                _ => None,
            })
            .collect();
        if files.is_empty() {
            return;
        }
        let folder = match self.working_folder_of(conv).await {
            Ok(Some(folder)) => folder,
            Ok(None) => return,
            Err(e) => {
                eprintln!("papote-core: {}: no folder to place files in: {e}", conv.id);
                return;
            }
        };
        for (id, path) in files {
            if let Err(e) = self.file_staging.place(&id, &folder, &path).await {
                eprintln!(
                    "papote-core: {}: file {id} not placed at {path}: {e}",
                    conv.id
                );
            }
        }
    }

    /// Deletes every staged file whose record is gone: dropped unsent, purged with its
    /// conversation, or left by a failure. Returns how many. Called at start, after the purge
    /// of unsent attachments.
    pub(super) async fn sweep_staged_files(&self) -> Result<usize, EngineError> {
        let mut swept = 0;
        for id in self.file_staging.staged().await.map_err(staging_error)? {
            if self.ports.store.file_attachment(&id).await?.is_none() {
                self.file_staging.remove(&id).await.map_err(staging_error)?;
                swept += 1;
            }
        }
        Ok(swept)
    }

    /// A file whose conversation is shown (not pending deletion).
    async fn shown_file(&self, id: &AttachmentId) -> Result<FileAttachment, EngineError> {
        let file = self
            .ports
            .store
            .file_attachment(id)
            .await?
            .ok_or_else(|| unknown(id))?;
        match self.ports.store.conversation(&file.conversation).await? {
            Some(_) => Ok(file),
            None => Err(unknown(id)),
        }
    }
}

fn too_big(size: u64) -> EngineError {
    EngineError::Invalid(format!(
        "the file is {size} bytes, over the limit of {FILE_MAX_BYTES} (50 MB)"
    ))
}

fn staging_error(e: StagingError) -> EngineError {
    match e {
        StagingError::Io(why) => {
            EngineError::Store(crate::store::StoreError::Backend(format!("staging: {why}")))
        }
        other => EngineError::Invalid(other.to_string()),
    }
}

fn unknown(id: &AttachmentId) -> EngineError {
    EngineError::not_found(
        NotFoundReason::UnknownAttachment,
        format!("attachment {id}"),
    )
}
