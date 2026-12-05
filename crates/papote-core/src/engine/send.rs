//! Sending the person's message: its text and the images uploaded for it, saved with the turn
//! it starts in one commit, the images tied to the message in that same commit.

use super::{Engine, EngineError};
use crate::attachment::{AttachmentTie, describe};
use crate::conversation::{ConversationState, Turn, TurnStatus, usd_to_micros};
use crate::ids::{AttachmentId, ConversationId, MessageId, RunId};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::store::ChangeSet;
use std::collections::HashSet;

/// The title of a conversation whose first message holds images and no text.
const IMAGE_TITLE: &str = "Image";

impl Engine {
    /// Saves the person's message and starts a turn. Returns the turn, to pass to [`Engine::drive`].
    /// On `your-turn` or `done` (a done conversation resumes like one on the person's turn);
    /// `Conflict` on `ended` (reopen it first) and while a turn runs or waits on a card.
    pub async fn send(&self, id: &ConversationId, text: &str) -> Result<RunId, EngineError> {
        self.send_with(id, text, &[]).await
    }

    /// [`Engine::send`] with images: each an unsent attachment of this conversation
    /// (`Invalid` otherwise, as for more than [`crate::attachment::ImageLimits::per_message`]
    /// or one named twice). The text may then be empty. The message holds the images first,
    /// in the order given, then the text.
    pub async fn send_with(
        &self,
        id: &ConversationId,
        text: &str,
        attachments: &[AttachmentId],
    ) -> Result<RunId, EngineError> {
        let text = text.trim();
        if text.is_empty() && attachments.is_empty() {
            return Err(EngineError::Invalid("the message is empty".into()));
        }
        self.check_image_list(attachments)?;
        let _hold = self.hold(id)?;
        let mut conv = self.conversation(id).await?;
        if conv.state == ConversationState::Ended {
            return Err(EngineError::Conflict(
                "the conversation is ended; reopen it first".into(),
            ));
        }
        if !matches!(
            conv.state,
            ConversationState::YourTurn | ConversationState::Done
        ) {
            return Err(EngineError::Conflict(
                "a turn is already running or waiting for a card".into(),
            ));
        }
        let mut blocks = self.image_blocks(id, attachments).await?;
        if !text.is_empty() {
            blocks.push(Block::Text {
                text: text.to_owned(),
            });
        }
        let settings = self.settings_of(&conv).await?;
        let now = self.ports.clock.now();
        let turn = Turn {
            id: RunId::generate(self.ports.ids.as_ref()),
            conversation_id: id.clone(),
            status: TurnStatus::Running,
            steps: 0,
            step_allowance: settings.max_steps_per_turn,
            cost_micros: 0,
            cost_allowance_micros: usd_to_micros(settings.max_cost_per_turn),
            interrupted: false,
            started_at: now,
            ended_at: None,
            parent: None,
        };
        let msg = Message {
            id: MessageId::generate(self.ports.ids.as_ref()),
            conversation_id: id.clone(),
            turn_id: turn.id.clone(),
            role: Role::User,
            status: MessageStatus::Complete,
            created_at: now,
            blocks,
        };
        conv.state = ConversationState::Working;
        conv.next_message = None;
        conv.updated_at = now;
        conv.message_count = conv.message_count.saturating_add(1);
        if conv.title.is_empty() {
            conv.title = if text.is_empty() {
                IMAGE_TITLE.to_owned()
            } else {
                title_from(text)
            };
        }
        let ties = attachments
            .iter()
            .map(|a| AttachmentTie {
                attachment: a.clone(),
                conversation: id.clone(),
                message: msg.id.clone(),
            })
            .collect();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            messages: vec![msg.clone()],
            turns: vec![turn.clone()],
            attachments: ties,
            ..Default::default()
        })
        .await?;
        self.publish_message(&msg);
        self.publish_conversation(&conv);
        Ok(turn.id)
    }

    /// The count and the repeats of a send's images, before anything is read.
    fn check_image_list(&self, attachments: &[AttachmentId]) -> Result<(), EngineError> {
        let max = self.image_limits.per_message;
        if attachments.len() > max {
            return Err(EngineError::Invalid(format!(
                "{} images in one message, over the limit of {max}",
                attachments.len()
            )));
        }
        let mut seen = HashSet::new();
        if let Some(twice) = attachments.iter().find(|a| !seen.insert(*a)) {
            return Err(EngineError::Invalid(format!(
                "attachment {twice} is named twice"
            )));
        }
        Ok(())
    }

    /// The `Image` block of each attachment, each checked to be an unsent one of `conv`.
    async fn image_blocks(
        &self,
        conv: &ConversationId,
        attachments: &[AttachmentId],
    ) -> Result<Vec<Block>, EngineError> {
        let mut blocks = Vec::with_capacity(attachments.len());
        for id in attachments {
            let found = self.ports.store.attachment(id).await?;
            let attachment = match found {
                Some(a) if &a.conversation == conv => a,
                _ => {
                    return Err(EngineError::Invalid(format!(
                        "attachment {id} is not one of this conversation"
                    )));
                }
            };
            if attachment.message.is_some() {
                let info = &attachment.info;
                return Err(EngineError::Invalid(format!(
                    "attachment {id} ({}) was already sent",
                    describe(info.mime, info.width, info.height)
                )));
            }
            blocks.push(Block::image(&attachment.info));
        }
        Ok(blocks)
    }
}

/// A title from the first message: its first line, at most 60 characters, no final full stop.
pub(super) fn title_from(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    let mut title: String = line.chars().take(60).collect();
    while title.ends_with('.') {
        title.pop();
    }
    title
}
