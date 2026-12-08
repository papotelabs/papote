//! The methods of the core's command tool (wiki: Core tools and cards › `papote.run_trimmed`):
//! its workspace grant for Settings › This workspace (`settings.coreGrant`,
//! `settings.changeCoreGrant`, named like `settings.agents` and `settings.setAgentDefault`), and
//! a saved output for the panel (`conversation.output`). Without command ports (a server
//! started without a sandbox) each is `-32002`, `conflict: commands are not available here`.

use crate::methods::App;
use crate::rpc::{RpcError, parse_params, to_json};
use papote_core::command::grant::CoreGrantChange;
use papote_core::command::output::OutputId;
use papote_core::ids::{ConversationId, WorkspaceSlug};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `settings.coreGrant` params; the result is the workspace's `CoreGrantView`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingsCoreGrantParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
}

/// `settings.changeCoreGrant` params: removals then additions, all or nothing; the result is
/// the grant as it now is (`CoreGrantView`). A program added is found on `PATH` now and its
/// path recorded; one found nowhere is granted without a path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingsChangeCoreGrantParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// What to add and take back.
    pub change: CoreGrantChange,
}

/// `conversation.output` params: lines of a saved command output; the result is an
/// `OutputPage` (at most 5,000 lines; ask again from `to + 1` for more).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ConversationOutputParams {
    /// The conversation the output belongs to.
    pub conversation: ConversationId,
    /// Its id, `out_<n>`.
    pub output: OutputId,
    /// First line, 1-based; absent: 1.
    #[serde(default)]
    #[ts(optional, type = "number")]
    pub from: Option<u64>,
    /// Last line, inclusive; absent: the last.
    #[serde(default)]
    #[ts(optional, type = "number")]
    pub to: Option<u64>,
}

impl App {
    /// `settings.coreGrant`.
    pub(crate) async fn core_grant(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsCoreGrantParams = parse_params(params)?;
        to_json(self.engine.core_grant(&p.workspace).await?)
    }

    /// `settings.corePermissions`: the same grant as the two lists of Settings › This workspace ›
    /// Permissions, each item with its words and size (`PermissionsView`).
    pub(crate) async fn core_permissions(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsCoreGrantParams = parse_params(params)?;
        to_json(self.engine.core_permissions(&p.workspace).await?)
    }

    /// `settings.changeCoreGrant`.
    pub(crate) async fn change_core_grant(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsChangeCoreGrantParams = parse_params(params)?;
        to_json(
            self.engine
                .change_core_grant(&p.workspace, &p.change)
                .await?,
        )
    }

    /// `conversation.output`.
    pub(crate) async fn conversation_output(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationOutputParams = parse_params(params)?;
        to_json(
            self.engine
                .read_output(&p.conversation, &p.output, p.from, p.to)
                .await?,
        )
    }
}
