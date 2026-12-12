//! A plugin view's asks of the person, which the shell sends on the person's press
//! ([`papote_core::plugin::plugin_asks`]; a backend asks through the plugin host instead):
//! - `conversation.propose { workspace, plugin, agent, task, title?, workingFolder? }` →
//!   `{ conversation }`: a new conversation of the workspace for that agent, the task unsent in
//!   its composer, marked as proposed by `plugin`. The shell opens it.
//! - `plugin.notify { workspace, plugin, title, body?, action?: { label, link } }` → `{}`: a
//!   bell entry of kind `notify` signed with the plugin's name.
//!
//! Both are the backend's rules: the plugin added to the workspace, ten proposals and five
//! notifications a minute per plugin and workspace, a link of its own workspace, a working
//! folder that is the workspace folder or inside it and exists. `-32602` for bad params or an
//! agent the workspace lacks, `-32001` for any other refusal. Each is logged in Activity.

use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::plugin_asks::{
    AskRefusal, PROPOSE, PluginNote, Proposal, notify_activity, propose_activity,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

/// The server method of a view's `notify`.
pub(crate) const PLUGIN_NOTIFY_METHOD: &str = "plugin.notify";

/// `conversation.propose` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ConversationProposeParams {
    /// The workspace of the view that asks.
    pub workspace: WorkspaceSlug,
    /// The plugin whose view asks: it must be added to `workspace`.
    pub plugin: PluginId,
    /// The agent's name (`assistant`, `<plugin>.<agent>`): one the workspace has.
    pub agent: String,
    /// The task, at most 20,000 characters: the composer's unsent text.
    pub task: String,
    /// The conversation's title, one line of at most 120 characters; absent: from the task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// An absolute folder to work in: the workspace folder or one inside it (a worktree Papote
    /// made is inside it). Absent: as any new conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub working_folder: Option<String>,
}

/// `conversation.propose` result (the backend's request answers the same).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConversationProposeResult {
    /// The new conversation: the shell navigates to it (`/w/<workspace>?c=<id>`).
    pub conversation: ConversationId,
}

/// The button of a `plugin.notify`: a link of the plugin's own workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginNotifyAction {
    /// 1 to 40 characters, one line.
    pub label: String,
    /// An in-app route or a `show:` link that stays in the workspace (`/w/<workspace>…`, any
    /// `ws=` naming it).
    pub link: String,
}

/// `plugin.notify` params (the backend's `notify` notification has the same fields but
/// `workspace` and `plugin`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginNotifyParams {
    /// The workspace of the view that asks.
    pub workspace: WorkspaceSlug,
    /// The plugin whose view asks: it must be added to `workspace`.
    pub plugin: PluginId,
    /// One line, 1 to 120 characters; the bell shows it after the plugin's name.
    pub title: String,
    /// Plain text, at most 2,000 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub body: Option<String>,
    /// The optional button.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub action: Option<PluginNotifyAction>,
}

/// A refused ask as the shell is told it.
pub(crate) fn rpc_error(refusal: &AskRefusal) -> RpcError {
    let code = if refusal.is_invalid() {
        codes::INVALID_PARAMS
    } else {
        codes::NOT_FOUND
    };
    RpcError::new(code, refusal.to_string())
}

/// `Ok` when `proposal` names no folder or one that is a folder on this machine: the core
/// reads no disk, so the server looks before it proposes.
pub(crate) async fn check_folder(proposal: &Proposal) -> Result<(), AskRefusal> {
    let Some(folder) = &proposal.working_folder else {
        return Ok(());
    };
    match tokio::fs::metadata(folder).await {
        Ok(m) if m.is_dir() => Ok(()),
        _ => Err(AskRefusal::Refused(format!(
            "{PROPOSE}: `workingFolder` {folder:?} is not a folder on this machine"
        ))),
    }
}

impl App {
    /// `conversation.propose` from a view.
    pub(crate) async fn conversation_propose(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationProposeParams = parse_params(params)?;
        // Nothing is logged for a workspace that does not exist.
        self.engine.check_workspace(&p.workspace).await?;
        let made = self.proposed(&p).await;
        let logged = propose_activity(&p.workspace, &p.plugin, Some(&p.agent), &made);
        self.activity.record(logged);
        let (conversation, _) = made.map_err(|e| rpc_error(&e))?;
        to_json(ConversationProposeResult { conversation })
    }

    async fn proposed(
        &self,
        p: &ConversationProposeParams,
    ) -> Result<(ConversationId, String), AskRefusal> {
        let proposal = Proposal::checked(
            p.agent.clone(),
            p.task.clone(),
            p.title.clone(),
            p.working_folder.clone(),
        )?;
        check_folder(&proposal).await?;
        let conv = self
            .engine
            .propose_conversation(&p.workspace, &p.plugin, &proposal)
            .await?;
        Ok((conv.id, conv.title))
    }

    /// `plugin.notify` from a view.
    pub(crate) async fn plugin_notify(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginNotifyParams = parse_params(params)?;
        self.engine.check_workspace(&p.workspace).await?;
        let mut note = json!({ "title": p.title });
        if let Some(body) = &p.body {
            note["body"] = json!(body);
        }
        if let Some(action) = &p.action {
            note["action"] = json!({ "label": action.label, "link": action.link });
        }
        let done = match PluginNote::parse(&p.workspace, &note) {
            Ok(note) => {
                let engine = &self.engine;
                engine.plugin_notify(&p.workspace, &p.plugin, &note).await
            }
            Err(e) => Err(e),
        };
        let logged = notify_activity(&p.workspace, &p.plugin, &p.title, &done);
        self.activity.record(logged);
        done.map_err(|e| rpc_error(&e))?;
        Ok(json!({}))
    }
}
