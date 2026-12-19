//! Images the person put in the answer to a `question` card (`QuestionAnswer::attachments`):
//! checked when the answer is saved, then given to the model with the tool result of
//! `papote.ask`, kept as a tool's images are ([`super::tool_images`]).

use super::tools::ToolStep;
use super::{Engine, EngineError};
use crate::ask::answer_text;
use crate::attachment::describe;
use crate::card::{QuestionAnswer, QuestionData, QuestionOutcome};
use crate::ids::{AttachmentId, ConversationId};
use crate::message::ToolImage;
use std::collections::HashSet;

impl Engine {
    /// Checks the images of `answers` as a send checks a message's: at most
    /// [`crate::attachment::ImageLimits::per_message`] in the whole card, none twice, each an
    /// unsent image of `conv` (a file is refused: only images go with an answer). `Invalid`
    /// otherwise, naming the question, and the card stays pending.
    pub(super) async fn check_answer_images(
        &self,
        conv: &ConversationId,
        answers: &[QuestionAnswer],
    ) -> Result<(), EngineError> {
        let all: Vec<(usize, &AttachmentId)> = answers
            .iter()
            .enumerate()
            .flat_map(|(i, a)| a.attachments.iter().map(move |id| (i, id)))
            .collect();
        let max = self.image_limits.per_message;
        if all.len() > max {
            return Err(EngineError::Invalid(format!(
                "{} images in one answer, over the limit of {max}",
                all.len()
            )));
        }
        let mut seen = HashSet::new();
        for (i, id) in all {
            if !seen.insert(id) {
                return Err(EngineError::Invalid(format!(
                    "question {i}: attachment {id} is named twice"
                )));
            }
            let Some(found) = self.ports.store.attachment(id).await? else {
                let reason = if self.ports.store.file_attachment(id).await?.is_some() {
                    "a file: only images can go with an answer"
                } else {
                    "not found"
                };
                return Err(EngineError::Invalid(format!(
                    "question {i}: attachment {id} is {reason}"
                )));
            };
            if &found.conversation != conv {
                return Err(EngineError::Invalid(format!(
                    "question {i}: attachment {id} is not one of this conversation"
                )));
            }
            if found.message.is_some() {
                let info = &found.info;
                return Err(EngineError::Invalid(format!(
                    "question {i}: attachment {id} ({}) was already sent",
                    describe(info.mime, info.width, info.height)
                )));
            }
        }
        Ok(())
    }

    /// The result of a `papote.ask` whose answers hold images: the answer's text, a line per
    /// question naming its images (or why one could not be read), and the images, which the
    /// commit of the result ties to its message. An image that is gone, sent elsewhere in the
    /// meantime or unreadable is named in the text, never silently left out.
    pub(super) async fn question_result(
        &self,
        conv: &ConversationId,
        data: &QuestionData,
        outcome: &QuestionOutcome,
    ) -> ToolStep {
        let mut content = answer_text(data, &outcome.answers);
        let mut images: Vec<ToolImage> = Vec::new();
        for (q, a) in data.questions.iter().zip(&outcome.answers) {
            let mut parts = Vec::new();
            for id in &a.attachments {
                match self.ports.store.attachment(id).await {
                    Ok(Some(found)) if &found.conversation == conv && found.message.is_none() => {
                        // The loader reads the bytes later and fails the turn when it cannot:
                        // read them now, so an unreadable image is named, not queued.
                        match self.ports.store.attachment_bytes(id).await {
                            Ok(Some(_)) => {}
                            Ok(None) => {
                                parts.push(format!("attachment {id} is no longer available"));
                                continue;
                            }
                            Err(e) => {
                                parts.push(format!("attachment {id} could not be read: {e}"));
                                continue;
                            }
                        }
                        let info = &found.info;
                        images.push(ToolImage::new(info, None));
                        parts.push(format!(
                            "image {} of this result ({})",
                            images.len(),
                            describe(info.mime, info.width, info.height)
                        ));
                    }
                    Ok(_) => parts.push(format!("attachment {id} is no longer available")),
                    Err(e) => parts.push(format!("attachment {id} could not be read: {e}")),
                }
            }
            if !parts.is_empty() {
                super::tool_images::push_line(
                    &mut content,
                    &format!("Attached to {}: {}", q.header, parts.join("; ")),
                );
            }
        }
        ToolStep::Pictured { content, images }
    }
}
