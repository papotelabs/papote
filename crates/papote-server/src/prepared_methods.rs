//! The `prepared.*` methods: the person's prepared-conversation presets of a workspace
//! (Settings › Prepared conversations), through the engine. Each answers the whole merged list,
//! so the shell replaces its copy; each change is also published at `["prepared", id]` on the
//! `workspace/<slug>` topic for the other windows. A malformed change is `-32602` and changes
//! nothing; an unknown workspace is `-32001`.

use crate::methods::App;
use crate::rpc::{RpcError, parse_params, to_json};
use papote_core::ids::WorkspaceSlug;
use papote_core::presets::merge::{GonePreset, PreparedPreset, PresetList};
use papote_core::presets::{PresetEdit, PresetId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `prepared.list` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PreparedListParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
}

/// `prepared.list` result, also that of `prepared.set`, `prepared.reset` and `prepared.delete`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PreparedListResult {
    /// The presets the workspace's plugins ship, with the person's changes, by plugin then
    /// manifest order; then the person's own, by number. Hidden ones included (`hidden`).
    pub presets: Vec<PreparedPreset>,
    /// The person's changes of presets no plugin of the workspace ships now (shown dimmed).
    pub gone: Vec<GonePreset>,
    /// The places whose wand button the person hid (**Show the wand button** off), sorted.
    pub wand_hidden: Vec<String>,
    /// The ids given to the presets a `prepared.set` added, in the order of its edits without
    /// `id`; empty for the other methods.
    pub added: Vec<PresetId>,
}

/// `prepared.set` params: edits applied all or none. At most 200.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PreparedSetParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// Each adds an own preset (no `id`), replaces one (`own.<n>`), or sets the person's change
    /// of a plugin's (`<plugin>.<entry>`), or sets a place (`place:<place>`, `{ wandHidden }`).
    pub presets: Vec<PresetEdit>,
}

/// `prepared.reset` and `prepared.delete` params. At most 200 ids.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PreparedIdsParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// `reset`: plugin presets whose title, icon, prompt and setup go back to the plugin's
    /// (hidden and order kept). `delete`: presets whose every change goes; an own one is
    /// removed.
    pub ids: Vec<PresetId>,
}

fn result(list: PresetList, added: Vec<PresetId>) -> Result<Value, RpcError> {
    to_json(PreparedListResult {
        presets: list.presets,
        gone: list.gone,
        wand_hidden: list.wand_hidden,
        added,
    })
}

impl App {
    /// `prepared.*` methods; `None` for another method.
    pub(crate) async fn call_prepared_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "prepared.list" => self.prepared_list(params).await,
            "prepared.set" => self.prepared_set(params).await,
            "prepared.reset" => self.prepared_reset(params).await,
            "prepared.delete" => self.prepared_delete(params).await,
            "prepared.render" => self.prepared_render(params).await,
            "prepared.start" => self.prepared_start(params).await,
            "prepared.check" => self.prepared_check(params).await,
            _ => return None,
        })
    }

    async fn prepared_list(&self, params: Value) -> Result<Value, RpcError> {
        let p: PreparedListParams = parse_params(params)?;
        result(self.engine.prepared_list(&p.workspace).await?, Vec::new())
    }

    async fn prepared_set(&self, params: Value) -> Result<Value, RpcError> {
        let p: PreparedSetParams = parse_params(params)?;
        let (list, added) = self.engine.set_prepared(&p.workspace, p.presets).await?;
        result(list, added)
    }

    async fn prepared_reset(&self, params: Value) -> Result<Value, RpcError> {
        let p: PreparedIdsParams = parse_params(params)?;
        let list = self.engine.reset_prepared(&p.workspace, p.ids).await?;
        result(list, Vec::new())
    }

    async fn prepared_delete(&self, params: Value) -> Result<Value, RpcError> {
        let p: PreparedIdsParams = parse_params(params)?;
        let list = self.engine.delete_prepared(&p.workspace, p.ids).await?;
        result(list, Vec::new())
    }
}
