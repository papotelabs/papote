//! The review of a conversation an agent prepared (`papote.call_agent` in mode `new`), before
//! its task is sent: `conversation.reject` and `conversation.setWorkPlace`; and
//! `conversation.setTags`, which any conversation takes. Its title is `conversation.rename`'s,
//! its agent, provider, model, effort and approval level `conversation.choose`'s.
//!
//! Each change is published as any header change (`conversation/<id>`, `conversations`, the
//! workspace's topic) before the result; `conversation.reject` publishes `null` at the
//! conversation's key, as `conversation.delete` does, and `conversation.restore` undoes it.
//! A rejection also sets the preparer's card for the call (its `notification` card, on
//! `conversation/<preparer>` at `cards`) to status `declined`; the restore sets it back to
//! `null` and tells the preparer the conversation is back.
//!
//! Codes: `-32602` for unknown params, a conversation no agent prepared, a refused tag or
//! reason, or a place it cannot have; `-32001` for an unknown conversation; `-32002` once the
//! task was sent (reject, place), while a turn runs or waits on a card (tags), or while another
//! action holds the conversation.

use crate::methods::App;
use crate::rpc::{ConversationDeleteResult, RpcError, parse_params, to_json};
use papote_core::conversation::{Conversation, WorkPlace};
use papote_core::ids::ConversationId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `conversation.reject` params: the person rejects a conversation an agent prepared, its task
/// unsent. Its result is `conversation.delete`'s.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ConversationRejectParams {
    /// The prepared conversation, its task unsent.
    pub conversation: ConversationId,
    /// What the person typed, for the agent that prepared it: trimmed, at most 2000
    /// characters; absent or blank, none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
}

/// `conversation.setTags` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ConversationSetTagsParams {
    /// The conversation, neither `working` nor `needs-you`.
    pub conversation: ConversationId,
    /// Its tags, replacing its own: each lower-cased, its spaces made `-`, 1 to 32 characters;
    /// a repeat dropped; at most 12.
    pub tags: Vec<String>,
}

/// `conversation.setWorkPlace` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ConversationSetWorkPlaceParams {
    /// The prepared conversation, its task unsent.
    pub conversation: ConversationId,
    /// Where it is to work. `shared` only when the conversation that prepared it has a working
    /// folder; `own` only in a workspace with a plugin filling `conversation.workingFolder`.
    pub place: WorkPlace,
}

/// `conversation.setTags` and `conversation.setWorkPlace` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConversationReviewResult {
    /// The conversation as changed.
    pub conversation: Conversation,
}

impl App {
    /// `conversation.reject`, `conversation.setTags` and `conversation.setWorkPlace`; `None`
    /// for another method.
    pub(crate) async fn call_review_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "conversation.reject" => self.reject(params).await,
            "conversation.setTags" => self.set_tags(params).await,
            "conversation.setWorkPlace" => self.set_work_place(params).await,
            _ => return None,
        })
    }

    async fn reject(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationRejectParams = parse_params(params)?;
        self.engine
            .reject_prepared(&p.conversation, p.reason.as_deref())
            .await?;
        // The engine tells its purge timer of the deletion, as for `conversation.delete`.
        let undo_ms = self.engine.undo_window_ms();
        to_json(ConversationDeleteResult { undo_ms })
    }

    async fn set_tags(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationSetTagsParams = parse_params(params)?;
        let conversation = self.engine.set_tags(&p.conversation, &p.tags).await?;
        to_json(ConversationReviewResult { conversation })
    }

    async fn set_work_place(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationSetWorkPlaceParams = parse_params(params)?;
        let conversation = self.engine.set_work_place(&p.conversation, p.place).await?;
        to_json(ConversationReviewResult { conversation })
    }
}
