//! `conversation.unqueue` and `conversation.sendQueued`: the person's messages sent while a
//! turn ran (`conversation.send` answering `queued`), taken back or sent on their own.
//!
//! Codes: `-32602` for unknown params; `-32001` for an unknown conversation; `-32002`
//! (conflict) for a message no longer queued (read, taken back, or already handed to an
//! outside agent) and, for `sendQueued`, when none is queued or a turn is in progress;
//! `-32003` (busy, retry) while another action holds the conversation.

use crate::methods::App;
use crate::rpc::{ConversationSendResult, RpcError, parse_params, to_json};
use papote_core::ids::{ConversationId, MessageId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `conversation.unqueue` params. The message leaves with `null` at `["messages", id]` before
/// the result (`null`); its images are unsent attachments of the conversation again, to send
/// anew.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ConversationUnqueueParams {
    /// The conversation.
    pub conversation: ConversationId,
    /// The queued message to take back.
    pub message: MessageId,
}

/// `conversation.sendQueued` params: on the person's turn, a turn starts from the messages
/// still queued (left so by a restart), read in order. Its result is `conversation.send`'s,
/// with `turn` set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ConversationSendQueuedParams {
    /// The conversation.
    pub conversation: ConversationId,
}

impl App {
    /// `conversation.unqueue` and `conversation.sendQueued`; `None` for another method.
    pub(crate) async fn call_queue_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "conversation.unqueue" => self.unqueue(params).await,
            "conversation.sendQueued" => self.send_queued(params).await,
            _ => return None,
        })
    }

    async fn unqueue(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationUnqueueParams = parse_params(params)?;
        self.engine.unqueue(&p.conversation, &p.message).await?;
        to_json(())
    }

    async fn send_queued(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationSendQueuedParams = parse_params(params)?;
        let turn = self.engine.send_queued(&p.conversation).await?;
        self.spawn_turn(turn.clone());
        to_json(ConversationSendResult {
            turn: Some(turn),
            queued: None,
        })
    }
}
