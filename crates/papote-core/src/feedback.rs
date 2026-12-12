//! The person's rating of an agent's reply or of a whole conversation: a thumbs up or down and
//! an optional comment. One rating per target; it is kept in its own store table, not on the
//! conversation's header, so the person may rate while a turn runs.

use crate::ids::{ConversationId, MessageId};
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Longest comment, in characters.
pub const MAX_FEEDBACK_COMMENT: usize = 2_000;

/// The snapshot key of the rating of the whole conversation.
pub const CONVERSATION_KEY: &str = "conversation";

/// A thumbs up or down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Rating {
    /// Thumbs up.
    Up,
    /// Thumbs down.
    Down,
}

impl Rating {
    /// `up` or `down`.
    pub fn as_str(self) -> &'static str {
        match self {
            Rating::Up => "up",
            Rating::Down => "down",
        }
    }

    /// `thumbs up` or `thumbs down`, for texts.
    pub fn thumbs(self) -> &'static str {
        match self {
            Rating::Up => "thumbs up",
            Rating::Down => "thumbs down",
        }
    }
}

/// The person's rating of one target of a conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Feedback {
    /// The conversation.
    pub conversation_id: ConversationId,
    /// The assistant message rated; `None` for the whole conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub message: Option<MessageId>,
    /// Thumbs up or down.
    pub rating: Rating,
    /// What the person said about it, trimmed, at most [`MAX_FEEDBACK_COMMENT`] characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub comment: Option<String>,
    /// When it was first set.
    pub created_at: Timestamp,
    /// When it was last set.
    pub updated_at: Timestamp,
}

impl Feedback {
    /// Its snapshot key: see [`feedback_key`].
    pub fn key(&self) -> String {
        feedback_key(self.message.as_ref())
    }
}

/// The snapshot key of a target: `"conversation"` for the whole conversation, else the
/// message id.
pub fn feedback_key(message: Option<&MessageId>) -> String {
    match message {
        None => CONVERSATION_KEY.to_owned(),
        Some(id) => id.to_string(),
    }
}

/// A comment as kept: trimmed, `None` when blank. Refused (with the reason) when longer than
/// [`MAX_FEEDBACK_COMMENT`] characters once trimmed.
pub fn clean_comment(comment: Option<&str>) -> Result<Option<String>, String> {
    let Some(text) = comment.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    let count = text.chars().count();
    if count > MAX_FEEDBACK_COMMENT {
        return Err(format!(
            "the comment is {count} characters; at most {MAX_FEEDBACK_COMMENT}"
        ));
    }
    Ok(Some(text.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_comment_is_dropped_and_others_trimmed() {
        assert_eq!(clean_comment(None), Ok(None));
        assert_eq!(clean_comment(Some("  \n\t ")), Ok(None));
        assert_eq!(clean_comment(Some("  good \n")), Ok(Some("good".into())));
    }

    #[test]
    fn the_comment_is_capped_in_characters() {
        let ok = "é".repeat(MAX_FEEDBACK_COMMENT);
        assert_eq!(clean_comment(Some(&ok)), Ok(Some(ok.clone())));
        let long = "é".repeat(MAX_FEEDBACK_COMMENT + 1);
        assert!(clean_comment(Some(&long)).is_err());
        // Padding does not count.
        let padded = format!("  {ok}  ");
        assert_eq!(clean_comment(Some(&padded)), Ok(Some(ok)));
    }

    #[test]
    fn the_key_names_the_target() {
        assert_eq!(feedback_key(None), "conversation");
    }

    #[test]
    fn the_wire_is_camel_case_with_lowercase_ratings() {
        let json = serde_json::json!({
            "conversationId": "c_01ARZ3NDEKTSV4RRFFQ69G5FAV",
            "rating": "down",
            "createdAt": 1,
            "updatedAt": 2,
        });
        let f: Feedback =
            serde_json::from_value(json.clone()).expect("a rating of the conversation");
        assert_eq!(f.rating, Rating::Down);
        assert_eq!(f.message, None);
        assert_eq!(f.key(), "conversation");
        assert_eq!(serde_json::to_value(&f).expect("serialises"), json);
    }
}
