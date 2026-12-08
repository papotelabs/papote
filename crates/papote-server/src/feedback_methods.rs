//! `conversation.rate` and `conversation.unrate`: the person's thumbs up or down, with an
//! optional comment, on an agent's reply or on a whole conversation (wiki: Feedback). Allowed
//! while a turn runs. The rating reaches `conversation/<id>` as a patch at
//! `["feedback", key]` (the whole rating, or `null` when removed) before the result; the
//! agent's next step is told of it.
//!
//! Codes: `-32602` for unknown params, a message that is not the agent's, or a comment over
//! 2,000 characters; `-32001` for an unknown conversation or message, or (`unrate`) no rating.

use crate::methods::App;
use crate::rpc::{RpcError, parse_params, to_json};
use papote_core::feedback::Rating;
use papote_core::ids::{ConversationId, MessageId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `conversation.rate` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ConversationRateParams {
    /// The conversation.
    pub conversation: ConversationId,
    /// The assistant message to rate; absent: the whole conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub message: Option<MessageId>,
    /// Thumbs `up` or `down`.
    pub rating: Rating,
    /// What the person says of it: trimmed, a blank one dropped, at most 2,000 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub comment: Option<String>,
}

/// `conversation.unrate` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ConversationUnrateParams {
    /// The conversation.
    pub conversation: ConversationId,
    /// The message whose rating goes; absent: the conversation's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub message: Option<MessageId>,
}

impl App {
    /// `conversation.rate` and `conversation.unrate`; `None` for another method.
    pub(crate) async fn call_feedback_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "conversation.rate" => self.rate(params).await,
            "conversation.unrate" => self.unrate(params).await,
            _ => return None,
        })
    }

    async fn rate(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationRateParams = parse_params(params)?;
        let feedback = self
            .engine
            .set_feedback(
                &p.conversation,
                p.message.as_ref(),
                p.rating,
                p.comment.as_deref(),
            )
            .await?;
        to_json(feedback)
    }

    async fn unrate(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationUnrateParams = parse_params(params)?;
        self.engine
            .remove_feedback(&p.conversation, p.message.as_ref())
            .await?;
        to_json(())
    }
}
