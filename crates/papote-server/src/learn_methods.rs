//! `conversation.learn` and `conversation.learnEstimate` (wiki: Learning from conversations):
//! the person's selection of conversations, the estimate shown before the run, and the start
//! of the teacher's run, driven in its own task like a sent message's.

use crate::methods::App;
use crate::rpc::{RpcError, parse_params, to_json};
use papote_core::choice::ChoicePatch;
use papote_core::conversation::Conversation;
use papote_core::ids::{ConversationId, RunId, WorkspaceSlug};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `conversation.learn` and `conversation.learnEstimate` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ConversationLearnParams {
    /// The workspace the conversations are in.
    pub workspace: WorkspaceSlug,
    /// The conversations to learn from, at least one, each once, none running or waiting on a card.
    pub conversations: Vec<ConversationId>,
    /// The teacher's provider, model and effort, where they differ from its default (the
    /// `best` tier); its `agent` is ignored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub choice: Option<ChoicePatch>,
}

/// `conversation.learn` result: the teacher's conversation and its first turn, already
/// running. Its patches precede it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConversationLearnResult {
    /// The teacher's conversation, tagged `learning`.
    pub conversation: Conversation,
    /// Its first turn.
    pub turn: RunId,
}

impl App {
    /// `conversation.learn*`; `None` for another method.
    pub(crate) async fn call_learn_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "conversation.learnEstimate" => self.learn_estimate(params).await,
            "conversation.learn" => self.learn(params).await,
            _ => return None,
        })
    }

    async fn learn_estimate(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationLearnParams = parse_params(params)?;
        let estimate = self
            .engine
            .learn_estimate(
                &p.workspace,
                &p.conversations,
                &p.choice.unwrap_or_default(),
            )
            .await?;
        to_json(estimate)
    }

    async fn learn(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationLearnParams = parse_params(params)?;
        let (conversation, turn) = self
            .engine
            .learn(
                &p.workspace,
                &p.conversations,
                &p.choice.unwrap_or_default(),
            )
            .await?;
        self.spawn_turn(turn.clone());
        to_json(ConversationLearnResult { conversation, turn })
    }
}
