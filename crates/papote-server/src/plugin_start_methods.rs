//! A plugin view's request to start conversations, in two steps so the person's go-ahead binds
//! to what the card showed ([`papote_core::plugin::plugin_start`]; never a backend's: the plugin
//! host answers no such request):
//! - `conversation.startPrepare { workspace, plugin, conversations: [{ agent, task, title? }] }`
//!   → `{ token, conversations: [{ agent, title, task }] }`: the list checked as
//!   `conversation.propose` checks each entry and kept under a one-time token. Nothing starts.
//!   The shell draws its card from the answer.
//! - `conversation.start { workspace, plugin, token }` → `{ started: [{ id, title }] }`: the
//!   person pressed Start. Exactly the kept list starts, each conversation running at once.
//! - `conversation.startCancel { workspace, plugin, token }` → `{}`: drops the token.
//!
//! `-32602` for bad params or an agent the workspace lacks, `-32001` for any other refusal (a
//! token unknown, expired, used or another plugin's; past ten conversations a minute, counted
//! with `conversation.propose`). Each start and each refusal is logged in Activity, never with
//! the token.

use crate::methods::App;
use crate::plugin_asks_methods::rpc_error;
use crate::rpc::{RpcError, parse_params, to_json};
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::plugin_asks::AskRefusal;
use papote_core::plugin::plugin_start::{
    START, START_CANCEL, START_PREPARE, StartInput, start_activities,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

/// The go-ahead's token: unguessable, one use, never written in a log or an error.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StartToken(String);

impl std::fmt::Debug for StartToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StartToken(..)")
    }
}

/// One conversation a view asks to start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ConversationStartInput {
    /// The agent's name (`assistant`, `<plugin>.<agent>`): one the workspace has.
    pub agent: String,
    /// The task, at most 20,000 characters: the conversation's first message.
    pub task: String,
    /// The conversation's title, one line of at most 120 characters; absent: from the task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
}

/// `conversation.startPrepare` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ConversationStartPrepareParams {
    /// The workspace of the view that asks.
    pub workspace: WorkspaceSlug,
    /// The plugin whose view asks: it must be added to `workspace`.
    pub plugin: PluginId,
    /// One to ten conversations; the whole list is refused when one is not valid.
    pub conversations: Vec<ConversationStartInput>,
}

/// One conversation of a prepared list, as it will start: what the card shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConversationStartPrepared {
    /// The agent that will run it.
    pub agent: String,
    /// Its title: the one given, else made from the task.
    pub title: String,
    /// Its task, trimmed.
    pub task: String,
}

/// `conversation.startPrepare` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConversationStartPrepareResult {
    /// The go-ahead to send back with `conversation.start` (or `conversation.startCancel`):
    /// good once, for ten minutes, for this workspace and plugin.
    #[ts(type = "string")]
    pub token: StartToken,
    /// The list kept, in order.
    pub conversations: Vec<ConversationStartPrepared>,
}

/// `conversation.start` and `conversation.startCancel` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ConversationStartParams {
    /// The workspace of the view that asks.
    pub workspace: WorkspaceSlug,
    /// The plugin whose view asks: the one that prepared the list.
    pub plugin: PluginId,
    /// The token `conversation.startPrepare` answered.
    #[ts(type = "string")]
    pub token: StartToken,
}

/// A conversation that was started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConversationStartedItem {
    /// Its id.
    pub id: ConversationId,
    /// Its title.
    pub title: String,
}

/// `conversation.start` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConversationStartResult {
    /// The conversations started, in the list's order.
    pub started: Vec<ConversationStartedItem>,
}

/// Whether `method` is one of the three.
pub(crate) fn handles(method: &str) -> bool {
    matches!(method, START_PREPARE | START | START_CANCEL)
}

impl App {
    /// Routes `conversation.startPrepare`, `.start` and `.startCancel` (see [`handles`]).
    pub(crate) async fn call_plugin_start_method(
        &self,
        method: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        match method {
            START_PREPARE => self.conversation_start_prepare(params).await,
            START => self.conversation_start(params).await,
            _ => self.conversation_start_cancel(params).await,
        }
    }

    async fn conversation_start_prepare(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationStartPrepareParams = parse_params(params)?;
        // Nothing is logged for a workspace that does not exist.
        self.engine.check_workspace(&p.workspace).await?;
        let list = p
            .conversations
            .into_iter()
            .map(|c| StartInput::new(c.agent, c.task, c.title))
            .collect();
        match self
            .engine
            .prepare_starts(&p.workspace, &p.plugin, list)
            .await
        {
            Ok((token, entries)) => to_json(ConversationStartPrepareResult {
                token: StartToken(token),
                conversations: entries
                    .into_iter()
                    .map(|e| ConversationStartPrepared {
                        agent: e.agent,
                        title: e.title,
                        task: e.task,
                    })
                    .collect(),
            }),
            Err(refusal) => {
                self.log_start(&p.workspace, &p.plugin, &Err(refusal.clone()));
                Err(rpc_error(&refusal))
            }
        }
    }

    async fn conversation_start(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationStartParams = parse_params(params)?;
        self.engine.check_workspace(&p.workspace).await?;
        let run = self
            .engine
            .start_prepared(&p.workspace, &p.plugin, &p.token.0)
            .await;
        if !run.started.is_empty() {
            self.log_start(&p.workspace, &p.plugin, &Ok(run.started.clone()));
        }
        let result = ConversationStartResult {
            started: run
                .started
                .into_iter()
                .map(|s| ConversationStartedItem {
                    id: s.id,
                    title: s.title,
                })
                .collect(),
        };
        if let Some(failure) = run.failure {
            self.log_start(&p.workspace, &p.plugin, &Err(failure.clone()));
            let mut error = rpc_error(&failure);
            // A partway failure: the ones that run are in `data.started`, for the view to track.
            if !result.started.is_empty() {
                error.data = Some(to_json(&result)?);
            }
            return Err(error);
        }
        to_json(result)
    }

    async fn conversation_start_cancel(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationStartParams = parse_params(params)?;
        self.engine.check_workspace(&p.workspace).await?;
        self.engine
            .cancel_starts(&p.workspace, &p.plugin, &p.token.0);
        Ok(json!({}))
    }

    fn log_start(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        done: &Result<Vec<papote_core::plugin::plugin_start::StartedConversation>, AskRefusal>,
    ) {
        for entry in start_activities(ws, plugin, done) {
            self.activity.record(entry);
        }
    }
}
