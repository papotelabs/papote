//! The images a person uploads for a message (`attachment.add`, `attachment.remove`,
//! `attachment.get`) and the removal of those never sent; the files are in
//! [`super::file_attachments`]. None of them holds the conversation: an image may be attached
//! or removed while a turn runs, and the send ties only those still unsent, in its own commit
//! ([`crate::attachment::AttachmentTie`]).

use super::{Engine, EngineError};
use crate::attachment::{
    Attachment, AttachmentInfo, ImageFacts, ImageLimits, ImageMime, UNSENT_KEPT_MS, check_image,
};
use crate::conversation::ConversationState;
use crate::ids::{AttachmentId, ConversationId};
use crate::not_found::NotFoundReason;

impl Engine {
    /// Holds attached images to `limits` instead of the defaults.
    pub fn with_image_limits(mut self, limits: ImageLimits) -> Self {
        self.image_limits = limits;
        self
    }

    /// The limits attached images are held to, so a caller can refuse an upload too big
    /// before decoding it.
    pub fn image_limits(&self) -> ImageLimits {
        self.image_limits
    }

    /// Saves one image for the next message of `conv`, unsent. Its type and size come from
    /// its bytes. `Invalid` for an image refused by the limits (type, bytes, pixels, corrupt);
    /// `NotFound` for an unknown conversation; [`EngineError::Ended`] for an ended one.
    pub async fn add_attachment(
        &self,
        conv: &ConversationId,
        bytes: Vec<u8>,
    ) -> Result<AttachmentInfo, EngineError> {
        let conversation = self.conversation(conv).await?;
        if conversation.state == ConversationState::Ended {
            return Err(EngineError::Ended);
        }
        let facts = check_image(&bytes, &self.image_limits)
            .map_err(|refusal| EngineError::Invalid(refusal.to_string()))?;
        self.keep_image(conv, facts, bytes).await
    }

    /// Saves an image as an unsent attachment of `conv`.
    pub(super) async fn keep_image(
        &self,
        conv: &ConversationId,
        facts: ImageFacts,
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

    /// Removes an image or a file not yet sent (a file's staged bytes too). `NotFound` for an
    /// unknown one (or one of a conversation that is not shown); `Conflict` once a message
    /// holds it.
    pub async fn remove_attachment(&self, id: &AttachmentId) -> Result<(), EngineError> {
        if self.remove_file(id).await? {
            return Ok(());
        }
        let attachment = self.shown_attachment(id).await?;
        if attachment.message.is_some() || !self.ports.store.remove_unsent_attachment(id).await? {
            return Err(EngineError::Conflict(
                "the image is in a sent message; it stays with it".into(),
            ));
        }
        Ok(())
    }

    /// The type and bytes of an image of `conv`, sent or not. `NotFound` for an unknown
    /// conversation, and for an image unknown there (another conversation's included).
    pub async fn attachment_data(
        &self,
        conv: &ConversationId,
        id: &AttachmentId,
    ) -> Result<(ImageMime, Vec<u8>), EngineError> {
        self.conversation(conv).await?;
        let attachment = self
            .ports
            .store
            .attachment(id)
            .await?
            .filter(|a| &a.conversation == conv)
            .ok_or_else(|| unknown(id))?;
        let bytes = self
            .ports
            .store
            .attachment_bytes(id)
            .await?
            .ok_or_else(|| unknown(id))?;
        Ok((attachment.info.mime, bytes))
    }

    /// Removes the images and files uploaded more than a day ago and never sent, then every
    /// staged file whose record is gone (those, the files of conversations purged, those a
    /// failure left): call once at start, when no draft of the last run can send them any
    /// more. Returns how many attachments were removed and how many staged files deleted.
    pub async fn purge_unsent_attachments(&self) -> Result<(usize, usize), EngineError> {
        let before = self.ports.clock.now().0 - UNSENT_KEPT_MS;
        let removed = self
            .ports
            .store
            .purge_unsent_attachments(crate::time::Timestamp(before))
            .await?;
        let swept = self.sweep_staged_files().await?;
        Ok((removed, swept))
    }

    /// An attachment whose conversation is shown (not pending deletion).
    async fn shown_attachment(&self, id: &AttachmentId) -> Result<Attachment, EngineError> {
        let attachment = self
            .ports
            .store
            .attachment(id)
            .await?
            .ok_or_else(|| unknown(id))?;
        match self
            .ports
            .store
            .conversation(&attachment.conversation)
            .await?
        {
            Some(_) => Ok(attachment),
            None => Err(unknown(id)),
        }
    }
}

fn unknown(id: &AttachmentId) -> EngineError {
    EngineError::not_found(
        NotFoundReason::UnknownAttachment,
        format!("attachment {id}"),
    )
}
