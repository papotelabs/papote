//! The person's rating of an agent's reply or of a whole conversation: set, edited, removed.
//!
//! A rating has its own store table and does not take the conversation's hold, like
//! [`Engine::answer_refused`]: the person may rate while a turn runs, which writes the header
//! back on its own. The agent's **next step gets a note** of each change, through the notes
//! queue of [`super::refused`]. The notes are in memory: one not yet sent is lost when the
//! server restarts (the rating itself is saved).

use super::{Engine, EngineError};
use crate::feedback::{Feedback, Rating, clean_comment};
use crate::ids::{ConversationId, MessageId};
use crate::message::{Block, Message, Role};
use crate::not_found::NotFoundReason;
use crate::store::ChangeSet;

/// How many characters of a rated reply the note quotes.
const QUOTED_CHARS: usize = 80;

impl Engine {
    /// Sets the person's rating of `message` (an assistant message of the conversation) or, with
    /// `None`, of the whole conversation, replacing the one it had (the first `created_at` is
    /// kept). The same rating and comment again changes nothing and tells the agent nothing.
    /// Allowed in any state of the conversation, a running turn included. Errors: `NotFound`
    /// for an unknown or deleted conversation, or a message not in it; `Invalid` for a message
    /// that is not the agent's, or a comment over [`crate::feedback::MAX_FEEDBACK_COMMENT`].
    pub async fn set_feedback(
        &self,
        conversation: &ConversationId,
        message: Option<&MessageId>,
        rating: Rating,
        comment: Option<&str>,
    ) -> Result<Feedback, EngineError> {
        let comment = clean_comment(comment).map_err(EngineError::Invalid)?;
        self.conversation(conversation).await?;
        let quote = self.rated(conversation, message).await?;
        let before = self.rating(conversation, message).await?;
        let now = self.ports.clock.now();
        let feedback = Feedback {
            conversation_id: conversation.clone(),
            message: message.cloned(),
            rating,
            comment,
            created_at: before.as_ref().map_or(now, |f| f.created_at),
            updated_at: now,
        };
        if let Some(old) = &before
            && old.rating == feedback.rating
            && old.comment == feedback.comment
        {
            return Ok(old.clone());
        }
        self.commit(ChangeSet {
            feedback: vec![feedback.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_feedback(&feedback);
        let verb = if before.is_some() {
            "changed their rating of"
        } else {
            "rated"
        };
        let mut note = format!(
            "[Papote: the person {verb} {} {}.",
            target(message, &quote),
            feedback.rating.thumbs()
        );
        if let Some(comment) = &feedback.comment {
            note.push_str(&format!(" Their comment: {}", one_line(comment)));
        }
        note.push(']');
        self.push_note(conversation, note);
        Ok(feedback)
    }

    /// Removes the person's rating of `message`, or of the whole conversation with `None`, and
    /// tells the agent at its next step. `NotFound` when there is none (or no such
    /// conversation).
    pub async fn remove_feedback(
        &self,
        conversation: &ConversationId,
        message: Option<&MessageId>,
    ) -> Result<(), EngineError> {
        self.conversation(conversation).await?;
        if self.rating(conversation, message).await?.is_none() {
            return Err(EngineError::not_found(
                NotFoundReason::UnknownConversation,
                format!("no rating of {} to remove", target_name(message)),
            ));
        }
        self.commit(ChangeSet {
            feedback_removed: vec![(conversation.clone(), message.cloned())],
            ..Default::default()
        })
        .await?;
        self.publish_feedback_removed(conversation, message);
        let quote = self.rated(conversation, message).await.unwrap_or_default();
        self.push_note(
            conversation,
            format!(
                "[Papote: the person removed their rating of {}.]",
                target(message, &quote)
            ),
        );
        Ok(())
    }

    /// The rating of a target now, if any.
    async fn rating(
        &self,
        conversation: &ConversationId,
        message: Option<&MessageId>,
    ) -> Result<Option<Feedback>, EngineError> {
        Ok(self
            .ports
            .store
            .feedback(conversation)
            .await?
            .into_iter()
            .find(|f| f.message.as_ref() == message))
    }

    /// For a message target: checks the message is an assistant message of the conversation and
    /// returns the start of its text. Empty for the whole conversation.
    async fn rated(
        &self,
        conversation: &ConversationId,
        message: Option<&MessageId>,
    ) -> Result<String, EngineError> {
        let Some(id) = message else {
            return Ok(String::new());
        };
        let messages = self.ports.store.messages(conversation).await?;
        let found = messages.iter().find(|m| &m.id == id).ok_or_else(|| {
            EngineError::not_found(
                NotFoundReason::UnknownConversation,
                format!("message {id} in conversation {conversation}"),
            )
        })?;
        if found.role != Role::Assistant {
            return Err(EngineError::Invalid(
                "only a reply of the agent can be rated".into(),
            ));
        }
        Ok(quote_of(found))
    }

    /// Queues a note for the conversation's next step.
    pub(super) fn push_note(&self, conversation: &ConversationId, note: String) {
        self.permits()
            .notes
            .entry(conversation.clone())
            .or_default()
            .push(note);
    }
}

/// What a note calls the target: the whole conversation, or the reply with its start.
fn target(message: Option<&MessageId>, quote: &str) -> String {
    match message {
        None => "this whole conversation".to_owned(),
        Some(id) if quote.is_empty() => format!("your reply {id}"),
        Some(id) => format!("your reply {id} (\"{quote}\")"),
    }
}

fn target_name(message: Option<&MessageId>) -> String {
    match message {
        None => "the conversation".to_owned(),
        Some(id) => format!("message {id}"),
    }
}

/// The start of a message's text, on one line, cut at [`QUOTED_CHARS`] with `…`.
fn quote_of(m: &Message) -> String {
    let text: Vec<&str> = m
        .blocks
        .iter()
        .filter_map(|b| match b {
            Block::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    // Its quotes become single ones, so they cannot end the quotation.
    let line = one_line(&text.join(" ")).replace('"', "'");
    let mut chars = line.chars();
    let head: String = chars.by_ref().take(QUOTED_CHARS).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// `text` with every run of whitespace (line breaks included) as one space, so a note is one
/// line.
pub(super) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
