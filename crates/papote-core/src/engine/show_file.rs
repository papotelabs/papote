//! `papote.show_file`: reads the files of the working folder and keeps each as an attachment
//! of the conversation: an image like a tool's image, in the store; any other file as a file
//! attachment, its bytes in the staging folder (never placed in the working folder). The
//! commit of the tool's result ties them all to its message ([`kept_ties`]), so they stay
//! and go with the conversation. The result names the files; it carries no bytes.
//!
//! The person's window reads them back: an image with `attachment.get`
//! ([`Engine::attachment_data`]), any other file with `attachment.getFile`
//! ([`Engine::file_data`]), in parts under the frame's limit.

use super::core_tools::failed;
use super::drive::Run;
use super::tool_step::ToolStep;
use super::{Engine, EngineError};
use crate::attachment::file::{
    FILE_MAX_BYTES, FILE_PART_MAX_BYTES, StagingError, placed_path, safe_name,
};
use crate::attachment::{
    Attachment, AttachmentInfo, AttachmentTie, FileAttachment, FileAttachmentInfo, ImageRefusal,
    check_image, sniff,
};
use crate::card::CardBody;
use crate::ids::{AttachmentId, ConversationId, MessageId, ToolCallId};
use crate::not_found::NotFoundReason;
use crate::show_file::{
    self, FileCardData, FolderFiles, FolderReadError, ShownFile, mime_of, parse_show_file,
};
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;

/// A slice of a file shown to the person ([`Engine::file_data`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePart {
    /// The file's name.
    pub name: String,
    /// The file's whole size in bytes.
    pub size: u64,
    /// Where this slice starts.
    pub offset: u64,
    /// The slice: at most [`FILE_PART_MAX_BYTES`], empty at or past the end.
    pub bytes: Vec<u8>,
}

/// The ties of the attachments `kept` for the tool message `message`, for the commit that
/// saves it.
pub(super) fn kept_ties(
    kept: &[AttachmentId],
    conversation: &ConversationId,
    message: &MessageId,
) -> Vec<AttachmentTie> {
    kept.iter()
        .map(|attachment| AttachmentTie {
            attachment: attachment.clone(),
            conversation: conversation.clone(),
            message: message.clone(),
        })
        .collect()
}

impl Engine {
    /// Reads the working folder's files through `files` for `papote.show_file`.
    pub fn with_folder_files(mut self, files: Arc<dyn FolderFiles>) -> Self {
        self.folder_files = files;
        self
    }

    /// `papote.show_file`: every file is read and kept, or the call fails naming the path at
    /// fault and nothing is kept.
    pub(super) async fn show_file_tool(
        &self,
        run: &Run,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let call = match parse_show_file(input, self.image_limits.per_message) {
            Ok(call) => call,
            Err(e) => return failed(e),
        };
        let folder = match self.working_folder_of(&run.conv).await {
            Ok(Some(folder)) => folder,
            Ok(None) => return failed("this workspace has no folder to read files from"),
            Err(e) => return failed(e.to_string()),
        };
        let mut shown: Vec<ShownFile> = Vec::new();
        for (given, clean) in call.paths {
            match self.keep_shown(&run.conv.id, &folder, &given, &clean).await {
                Ok(file) => shown.push(file),
                Err(e) => {
                    self.discard_shown(&shown).await;
                    return failed(e);
                }
            }
        }
        let data = FileCardData {
            caption: call.caption,
            files: shown,
        };
        let content = show_file::shown_text(&data);
        let kept = data.files.iter().map(|f| f.attachment.clone()).collect();
        let text = show_file::fallback(&data);
        let mut card = self.new_card(&run.turn, Some(id.clone()), CardBody::File(data), text);
        card.status = None;
        ToolStep::ShownKept {
            content,
            card: Box::new(card),
            kept,
        }
    }

    /// Reads one file and keeps it, unsent, as an attachment of `conv`. The error text names
    /// `given`.
    async fn keep_shown(
        &self,
        conv: &ConversationId,
        folder: &Path,
        given: &str,
        clean: &str,
    ) -> Result<ShownFile, String> {
        let bytes = self
            .folder_files
            .read(folder, clean, u64::from(FILE_MAX_BYTES))
            .await
            .map_err(|e| read_failure(given, &e))?;
        let name = clean.rsplit('/').next().unwrap_or(clean).to_owned();
        let size = bytes.len() as u64;
        let at = |e: EngineError| format!("{given}: could not be kept: {e}");
        // An image by its first bytes is held to the image limits; anything else is a file.
        let (attachment, mime, image) = match sniff(&bytes) {
            Err(ImageRefusal::UnsupportedType) => {
                let info = self
                    .keep_file(conv, &name, bytes)
                    .await
                    .map_err(|e| match e {
                        EngineError::Invalid(why) => format!("{given}: {why}"),
                        other => at(other),
                    })?;
                (info.id, mime_of(&name).to_owned(), false)
            }
            _ => {
                let facts = check_image(&bytes, &self.image_limits)
                    .map_err(|refusal| format!("{given}: {refusal}"))?;
                let info = self.keep_image(conv, facts, bytes).await.map_err(at)?;
                (info.id, facts.mime.as_str().to_owned(), true)
            }
        };
        Ok(ShownFile {
            attachment,
            name,
            path: given.to_owned(),
            mime,
            bytes: size,
            image,
        })
    }

    /// Saves an image as an unsent attachment of `conv`.
    async fn keep_image(
        &self,
        conv: &ConversationId,
        facts: crate::attachment::ImageFacts,
        bytes: Vec<u8>,
    ) -> Result<AttachmentInfo, EngineError> {
        let size = u32::try_from(bytes.len())
            .map_err(|_| EngineError::Invalid("the image is too big".into()))?;
        let info = AttachmentInfo {
            id: AttachmentId::generate(self.ports.ids.as_ref()),
            mime: facts.mime,
            width: facts.width,
            height: facts.height,
            size,
        };
        let attachment = Attachment {
            info: info.clone(),
            conversation: conv.clone(),
            message: None,
            created_at: self.ports.clock.now(),
        };
        self.ports.store.add_attachment(attachment, bytes).await?;
        Ok(info)
    }

    /// Saves a file as an unsent file attachment of `conv`: its bytes staged first, so a
    /// record never names bytes that are not there.
    async fn keep_file(
        &self,
        conv: &ConversationId,
        name: &str,
        bytes: Vec<u8>,
    ) -> Result<FileAttachmentInfo, EngineError> {
        let size = u32::try_from(bytes.len())
            .ok()
            .filter(|s| *s <= FILE_MAX_BYTES)
            .ok_or_else(|| EngineError::Invalid("the file is too big".into()))?;
        let name = safe_name(name);
        let info = FileAttachmentInfo {
            id: AttachmentId::generate(self.ports.ids.as_ref()),
            path: placed_path(conv, &name),
            name,
            size,
        };
        let staging = &self.file_staging;
        staging.create(&info.id).await.map_err(staging_failure)?;
        if let Err(e) = staging.append(&info.id, 0, bytes).await {
            let _ = staging.remove(&info.id).await;
            return Err(staging_failure(e));
        }
        let record = FileAttachment {
            info: info.clone(),
            conversation: conv.clone(),
            message: None,
            created_at: self.ports.clock.now(),
        };
        if let Err(e) = self.ports.store.add_file_attachment(record).await {
            let _ = staging.remove(&info.id).await;
            return Err(e.into());
        }
        Ok(info)
    }

    /// Takes back what a failed call kept: the files first read, still unsent.
    async fn discard_shown(&self, shown: &[ShownFile]) {
        for file in shown {
            // Best effort: what is left unsent is swept at the next start.
            let _ = self
                .ports
                .store
                .remove_unsent_attachment(&file.attachment)
                .await;
            let _ = self.file_staging.remove(&file.attachment).await;
        }
    }

    /// Up to [`FILE_PART_MAX_BYTES`] of a file of `conv` that is no image, from `offset`: a
    /// file shown by `papote.show_file`. `NotFound` for an unknown conversation or file (one
    /// of another conversation included, and an image: see [`Engine::attachment_data`]).
    pub async fn file_data(
        &self,
        conv: &ConversationId,
        id: &AttachmentId,
        offset: u64,
    ) -> Result<FilePart, EngineError> {
        self.conversation(conv).await?;
        let unknown = || {
            EngineError::not_found(
                NotFoundReason::UnknownAttachment,
                format!("attachment {id}"),
            )
        };
        let file = self
            .ports
            .store
            .file_attachment(id)
            .await?
            .filter(|f| &f.conversation == conv)
            .ok_or_else(unknown)?;
        let bytes = self
            .file_staging
            .read(id, offset, FILE_PART_MAX_BYTES)
            .await
            .map_err(staging_failure)?
            .ok_or_else(unknown)?;
        Ok(FilePart {
            name: file.info.name,
            size: u64::from(file.info.size),
            offset,
            bytes,
        })
    }
}

/// Why `given` could not be read, for the model.
fn read_failure(given: &str, e: &FolderReadError) -> String {
    format!("{given}: {e}")
}

fn staging_failure(e: StagingError) -> EngineError {
    match e {
        StagingError::Unavailable => {
            EngineError::Invalid("showing a file that is not an image is not available here".into())
        }
        StagingError::Io(why) => {
            EngineError::Store(crate::store::StoreError::Backend(format!("staging: {why}")))
        }
        other => EngineError::Invalid(other.to_string()),
    }
}
