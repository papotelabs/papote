//! Activity over the API: the topic `workspace/<slug>/activity` (snapshot and `set` patches of
//! the live window, from [`papote_core::plugin::activity_log`]) and the method `activity.list`,
//! which reads the whole stored log (SQLite, within the workspace's retention), newest first,
//! filtered and paged with `before`, without subscribing; and `activity.usage`, the totals of
//! that log per plugin over a window (24 h, 7 days, all retained), summed by the store.

use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::activity::{ActivityInterface, ActivityOutcome};
use papote_core::plugin::activity_log::{ActivityEntry, ActivityFilter, ActivitySnapshot};
use papote_core::plugin::usage::{PluginUsage, UsageWindow};
use papote_core::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `activity.list` params: a workspace's activity, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct ActivityListParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// Only this plugin's (its id, a plain string: a plugin since removed can be named).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub plugin: Option<String>,
    /// Only those that ended so (`refused` for the refusals).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub outcome: Option<ActivityOutcome>,
    /// Only entries numbered below this one: the next page after the oldest one shown. Pages
    /// reach past the topic's window, as far back as the store keeps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, as = "Option<u32>")]
    pub before: Option<u64>,
    /// At most this many; also the most there is room for (1000) when absent or larger.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<u32>,
    /// Only entries of this interface (`event`, `tool`, `request`, `user`, `http`…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub interface: Option<ActivityInterface>,
    /// Only entries whose `kind` starts with this text (`git.pull-request`, `request.`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<String>,
    /// Only entries for this conversation (its id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub conversation: Option<String>,
    /// Only entries recorded at or after this time (milliseconds since the epoch).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub since: Option<Timestamp>,
    /// Only entries recorded before this time (milliseconds since the epoch).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub until: Option<Timestamp>,
}

/// `activity.list` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ActivityListResult {
    /// Newest first.
    pub entries: Vec<ActivityEntry>,
}

/// `activity.usage` params: totals of a workspace's Activity log per plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct ActivityUsageParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// Only this plugin's (its id, a plain string: a plugin since removed can be named), or
    /// `papote` for the core's command tool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub plugin: Option<String>,
    /// The time covered, ending now: `24h`, `7d` or `all` (all the log retains).
    pub window: UsageWindow,
}

/// `activity.usage` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ActivityUsageResult {
    /// The window asked for.
    pub window: UsageWindow,
    /// One per plugin with at least one entry in the window, sorted by id: network requests,
    /// proxy connections, program runs, secret reads, file uses, refusals and failures, each a
    /// count with its bytes ([`papote_core::plugin::usage`]).
    pub plugins: Vec<PluginUsage>,
}

impl App {
    /// The snapshot of `workspace/<slug>/activity`; `-32001` for an unknown workspace.
    pub(crate) async fn activity_snapshot(
        &self,
        workspace: &WorkspaceSlug,
    ) -> Result<ActivitySnapshot, RpcError> {
        self.engine.check_workspace(workspace).await?;
        Ok(self.activity.snapshot(workspace))
    }

    /// `activity.*` methods; `None` for another method.
    pub(crate) async fn call_activity_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        match method {
            "activity.list" => Some(self.activity_list(params).await),
            "activity.usage" => Some(self.activity_usage(params).await),
            _ => None,
        }
    }

    async fn activity_usage(&self, params: Value) -> Result<Value, RpcError> {
        let p: ActivityUsageParams = parse_params(params)?;
        self.engine.check_workspace(&p.workspace).await?;
        let plugins = self
            .activity_writer
            .usage(&p.workspace, p.plugin.as_deref(), p.window)
            .await
            .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?;
        to_json(ActivityUsageResult {
            window: p.window,
            plugins,
        })
    }

    async fn activity_list(&self, params: Value) -> Result<Value, RpcError> {
        let p: ActivityListParams = parse_params(params)?;
        self.engine.check_workspace(&p.workspace).await?;
        let filter = ActivityFilter {
            plugin: p.plugin,
            outcome: p.outcome,
            before: p.before,
            limit: p.limit.map(|l| l as usize),
            interface: p.interface,
            kind: p.kind,
            conversation: p.conversation,
            since: p.since,
            until: p.until,
        };
        let entries = self
            .activity_writer
            .list(&p.workspace, &filter)
            .await
            .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?;
        to_json(ActivityListResult { entries })
    }
}
