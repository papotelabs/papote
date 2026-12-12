//! The `plugin.state.*` methods: a plugin's view state, a small key-value store per plugin and
//! workspace kept in the person's store ([`papote_core::plugin::view_state`]). The shell sends
//! them for a view, filling `workspace` and `plugin` from the view's own identity, never from
//! the view: a view reads and writes its own plugin's state only. Plugin backends have no way
//! to them.
//!
//! A bad key, a value over 16 KiB, past 200 keys or 256 KiB is `-32602` with the reason in
//! words; an unknown workspace or a plugin not added there is `-32001` with
//! `NotFoundData { reason }`.

use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::view_state::ViewStateError;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use ts_rs::TS;

/// `plugin.state.get` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginStateGetParams {
    /// The workspace (the view's).
    pub workspace: WorkspaceSlug,
    /// The plugin's id (the view's); it must be added there.
    pub plugin: String,
    /// Only these keys (at most 200); absent: every one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub keys: Option<Vec<String>>,
}

/// `plugin.state.get` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginStateGetResult {
    /// Each key with a value, to its JSON value; a key asked for that has none is absent.
    #[ts(type = "Record<string, unknown>")]
    pub values: BTreeMap<String, Value>,
}

/// `plugin.state.set` params: one key set, or removed with `null`. Answered `{}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginStateSetParams {
    /// The workspace (the view's).
    pub workspace: WorkspaceSlug,
    /// The plugin's id (the view's); it must be added there.
    pub plugin: String,
    /// 1 to 64 characters of `[A-Za-z0-9._-]`.
    pub key: String,
    /// Any JSON, at most 16 KiB written compactly; `null` removes the key.
    #[ts(type = "unknown")]
    pub value: Value,
}

impl From<ViewStateError> for RpcError {
    fn from(e: ViewStateError) -> Self {
        match e {
            ViewStateError::Plugin(e) => e.into(),
            ViewStateError::Invalid(why) => RpcError::new(codes::INVALID_PARAMS, why),
            ViewStateError::Store(e) => RpcError::new(codes::INTERNAL, e.to_string()),
        }
    }
}

impl App {
    /// `plugin.state.*` methods; `None` for another method.
    pub(crate) async fn call_view_state_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "plugin.state.get" => self.view_state_get(params).await,
            "plugin.state.set" => self.view_state_set(params).await,
            _ => return None,
        })
    }

    async fn view_state_get(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginStateGetParams = parse_params(params)?;
        let values = self
            .view_state
            .get(&p.workspace, &p.plugin, p.keys.as_deref())
            .await?;
        to_json(&PluginStateGetResult { values })
    }

    async fn view_state_set(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginStateSetParams = parse_params(params)?;
        self.view_state
            .set(&p.workspace, &p.plugin, &p.key, &p.value)
            .await?;
        Ok(json!({}))
    }
}
