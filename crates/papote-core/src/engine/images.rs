//! The bytes of the images a request carries (wiki: Conversations and agents › Images in
//! messages › What reaches each provider). The messages hold only references; the engine loads
//! the bytes for each model call, so presentation stays pure. A model that reads no image gets
//! none: its presentation, or the outside prompt, names each in a line of text.

use super::{Engine, EngineError};
use crate::attachment::{not_sent, unavailable};
use crate::choice::Choice;
use crate::ids::AttachmentId;
use crate::message::{Block, Message};
use crate::outside::SegmentImage;
use std::collections::BTreeMap;

impl Engine {
    /// Whether the model of `choice` reads images.
    pub(super) fn takes_images(&self, choice: &Choice) -> bool {
        self.choice_options()
            .takes_images(&choice.provider, &choice.model)
    }

    /// The bytes of every image of `messages`, each loaded once, a tool result's too. An image
    /// whose bytes the store no longer has becomes text saying so: the turn goes on without it.
    pub(super) async fn load_images(
        &self,
        messages: &mut [Message],
    ) -> Result<BTreeMap<AttachmentId, Vec<u8>>, EngineError> {
        let mut loaded = BTreeMap::new();
        for message in messages.iter_mut() {
            for block in message.blocks.iter_mut() {
                let Block::Image {
                    attachment,
                    mime,
                    width,
                    height,
                    ..
                } = block
                else {
                    continue;
                };
                if loaded.contains_key(attachment) {
                    continue;
                }
                match self.ports.store.attachment_bytes(attachment).await? {
                    Some(bytes) => {
                        loaded.insert(attachment.clone(), bytes);
                    }
                    None => {
                        *block = Block::Text {
                            text: unavailable(*mime, *width, *height),
                        };
                    }
                }
            }
        }
        self.load_tool_images(messages, &mut loaded).await?;
        Ok(loaded)
    }

    /// The images of the new message of a segment, in its order, for a model that reads
    /// them. Every other image of `message` becomes a text block naming it (the model reads
    /// none, or its bytes are gone), so the prompt built from it says what was left out.
    pub(super) async fn segment_images(
        &self,
        choice: &Choice,
        message: &mut Message,
    ) -> Result<Vec<SegmentImage>, EngineError> {
        if !self.takes_images(choice) {
            for block in message.blocks.iter_mut() {
                if let Block::Image {
                    mime,
                    width,
                    height,
                    ..
                } = block
                {
                    *block = Block::Text {
                        text: not_sent(*mime, *width, *height),
                    };
                }
            }
            return Ok(Vec::new());
        }
        let mut loaded = self.load_images(std::slice::from_mut(message)).await?;
        // A send never names an image twice, so each is moved out once.
        let images = message
            .blocks
            .iter()
            .filter_map(|block| match block {
                Block::Image {
                    attachment, mime, ..
                } => loaded
                    .remove(attachment)
                    .map(|data| SegmentImage { mime: *mime, data }),
                _ => None,
            })
            .collect();
        Ok(images)
    }
}
