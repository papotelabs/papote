//! `conversation.tools` and `conversation.setTools` (wiki: Conversations and agents › Tools of
//! a conversation): the person sees the tools a conversation has and those of its workspace it
//! lacks, and adds or removes one while it runs, for the conversation or also in its agent's
//! file. Both answer [`ConversationTools`]; a change while a turn runs reaches its next step.
//!
//! Codes: `-32602` for unknown params, a name that is no tool of the workspace, one the level
//! denies calls of, removing `ask`/`confirm`/`notify`, a conversation outside any workspace and
//! `file` where the agent's file cannot be written; `-32001` for an unknown conversation;
//! `-32002` for an ended one.

use crate::methods::App;
use crate::rpc::{RpcError, parse_params, to_json};
use papote_core::conversation_tools::ConversationTools;
use papote_core::ids::ConversationId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `conversation.tools` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ConversationToolsParams {
    /// The conversation.
    pub conversation: ConversationId,
}

/// `conversation.setTools` params: dotted tool names (`papote.read_conversation`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ConversationSetToolsParams {
    /// The conversation.
    pub conversation: ConversationId,
    /// Tools to add.
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub add: Vec<String>,
    /// Tools to remove.
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub remove: Vec<String>,
    /// Also in the agent's file (a workspace's own agent, or the Assistant's override).
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub file: bool,
}

impl App {
    /// `conversation.tools` and `conversation.setTools`; `None` for another method.
    pub(crate) async fn call_tools_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "conversation.tools" => self.conversation_tools(params).await,
            "conversation.setTools" => self.set_conversation_tools(params).await,
            _ => return None,
        })
    }

    async fn conversation_tools(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationToolsParams = parse_params(params)?;
        let tools: ConversationTools = self.engine.conversation_tools(&p.conversation).await?;
        to_json(tools)
    }

    async fn set_conversation_tools(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationSetToolsParams = parse_params(params)?;
        let tools = self
            .engine
            .set_conversation_tools(&p.conversation, &p.add, &p.remove, p.file)
            .await?;
        to_json(tools)
    }
}
