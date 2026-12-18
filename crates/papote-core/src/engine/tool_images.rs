//! Images a tool returned (wiki: Browser plugin, decision 6 and gap G4). They are kept as a
//! person's images are, as attachments tied to the tool message that holds the result; a model
//! that reads images gets them inside the result, any other a line naming each and where the
//! tool saved it ([`crate::message::ToolImage::not_sent`]).

use super::drive::Run;
use super::{Engine, EngineError};
use crate::attachment::{Attachment, AttachmentInfo, AttachmentTie, check_image, unavailable};
use crate::ids::{AttachmentId, ConversationId, MessageId, ToolCallId};
use crate::message::{Block, Message, ToolImage};
use crate::outside::{SegmentImage, ToolAnswer};
use crate::plugin::mcp::ReturnedImage;
use std::collections::{BTreeMap, HashMap};

impl Engine {
    /// Saves the images a tool returned as unsent attachments of `conv`, held to the image
    /// limits; the commit of the result ties them to its message ([`tool_image_ties`]). One
    /// refused (type, bytes, pixels, past the count of one message) is left out, and named
    /// in a note returned for the result's text so the model knows.
    pub(super) async fn keep_tool_images(
        &self,
        conv: &ConversationId,
        returned: Vec<ReturnedImage>,
    ) -> Result<(Vec<ToolImage>, Vec<String>), EngineError> {
        let limits = self.image_limits;
        let mut kept = Vec::new();
        let mut notes = Vec::new();
        for (n, image) in returned.into_iter().enumerate() {
            let n = n + 1;
            if kept.len() >= limits.per_message {
                notes.push(format!(
                    "[image {n} left out: over {} images in one result]",
                    limits.per_message
                ));
                continue;
            }
            let facts = match check_image(&image.bytes, &limits) {
                Ok(facts) => facts,
                Err(refusal) => {
                    notes.push(format!("[image {n} left out: {refusal}]"));
                    continue;
                }
            };
            // `check_image` held it under `max_bytes`, far below `u32::MAX`.
            let Ok(size) = u32::try_from(image.bytes.len()) else {
                notes.push(format!("[image {n} left out: too big]"));
                continue;
            };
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
            self.ports
                .store
                .add_attachment(attachment, image.bytes)
                .await?;
            kept.push(ToolImage::new(&info, image.path));
        }
        Ok((kept, notes))
    }

    /// A result of the tool `name` as an outside agent is sent it: its images loaded for a
    /// model that reads them, else named in its text, as a model call would carry them.
    pub(super) async fn tool_answer(
        &self,
        run: &Run,
        name: &str,
        mut content: String,
        is_error: bool,
        images: &[ToolImage],
    ) -> Result<ToolAnswer, EngineError> {
        let mut sent = Vec::new();
        if self.takes_images(&run.choice) {
            for image in images {
                match self.ports.store.attachment_bytes(&image.attachment).await? {
                    Some(data) => sent.push(SegmentImage {
                        mime: image.mime,
                        data,
                    }),
                    None => push_line(
                        &mut content,
                        &unavailable(image.mime, image.width, image.height),
                    ),
                }
            }
        } else {
            for image in images {
                push_line(&mut content, &image.not_sent(Some(name)));
            }
        }
        Ok(ToolAnswer {
            content,
            is_error,
            images: sent,
        })
    }

    /// Takes out of `images` each one that is no longer an unsent attachment of `conv`, named
    /// in `content` as a load names a lost one. Whether any was taken out.
    pub(super) async fn drop_vanished_images(
        &self,
        conv: &ConversationId,
        content: &mut String,
        images: &mut Vec<ToolImage>,
    ) -> Result<bool, EngineError> {
        let mut gone = Vec::new();
        for image in images.iter() {
            let unsent = matches!(
                self.ports.store.attachment(&image.attachment).await?,
                Some(a) if &a.conversation == conv && a.message.is_none()
            );
            if !unsent {
                gone.push(image.attachment.clone());
            }
        }
        for image in images.iter().filter(|i| gone.contains(&i.attachment)) {
            push_line(content, &unavailable(image.mime, image.width, image.height));
        }
        images.retain(|i| !gone.contains(&i.attachment));
        Ok(!gone.is_empty())
    }

    /// Loads the bytes of the images of the tool results of `messages` into `loaded`, each
    /// once. One whose bytes the store no longer has leaves the result, named in its text.
    pub(super) async fn load_tool_images(
        &self,
        messages: &mut [Message],
        loaded: &mut BTreeMap<AttachmentId, Vec<u8>>,
    ) -> Result<(), EngineError> {
        let results = messages
            .iter_mut()
            .flat_map(|m| m.blocks.iter_mut())
            .filter_map(|block| match block {
                Block::ToolResult {
                    content, images, ..
                } => Some((content, images)),
                _ => None,
            });
        for (content, images) in results {
            self.load_result_images(content, images, loaded).await?;
        }
        Ok(())
    }

    /// [`Engine::load_tool_images`] for one result: its `content` and `images`.
    async fn load_result_images(
        &self,
        content: &mut String,
        images: &mut Vec<ToolImage>,
        loaded: &mut BTreeMap<AttachmentId, Vec<u8>>,
    ) -> Result<(), EngineError> {
        let mut gone = Vec::new();
        for image in images.iter() {
            if loaded.contains_key(&image.attachment) {
                continue;
            }
            match self.ports.store.attachment_bytes(&image.attachment).await? {
                Some(bytes) => {
                    loaded.insert(image.attachment.clone(), bytes);
                }
                None => gone.push(image.attachment.clone()),
            }
        }
        for image in images.iter().filter(|i| gone.contains(&i.attachment)) {
            push_line(content, &unavailable(image.mime, image.width, image.height));
        }
        images.retain(|i| !gone.contains(&i.attachment));
        Ok(())
    }
}

/// For a model that reads no image: each tool result's images become lines of its text,
/// naming each and where the tool saved it, so every provider gets the same substitute. The
/// path is marked as the words of the plugin whose call the result answers, found among the
/// calls of `messages`.
pub(super) fn name_tool_images(messages: &mut [Message]) {
    let names: HashMap<ToolCallId, String> = messages
        .iter()
        .flat_map(Message::tool_calls)
        .map(|(id, name, _)| (id.clone(), name.to_owned()))
        .collect();
    for message in messages.iter_mut() {
        for block in message.blocks.iter_mut() {
            if let Block::ToolResult {
                tool_call_id,
                content,
                images,
                ..
            } = block
            {
                let tool = names.get(tool_call_id).map(String::as_str);
                for image in images.drain(..) {
                    push_line(content, &image.not_sent(tool));
                }
            }
        }
    }
}

/// The ties of `images`, new in the tool message `message`, for the commit that saves it.
pub(super) fn tool_image_ties(
    images: &[ToolImage],
    conversation: &ConversationId,
    message: &MessageId,
) -> Vec<AttachmentTie> {
    images
        .iter()
        .map(|image| AttachmentTie {
            attachment: image.attachment.clone(),
            conversation: conversation.clone(),
            message: message.clone(),
        })
        .collect()
}

/// Adds `line` to `content`, on a line of its own.
pub(super) fn push_line(content: &mut String, line: &str) {
    if !content.is_empty() {
        content.push('\n');
    }
    content.push_str(line);
}
