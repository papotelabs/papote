//! The person's `automation.*` methods (wiki: Automated notes › The host capability and the
//! server's methods): `automation.approve`, `automation.runNow` and `automation.revoke`. The
//! shell sends them itself, within a press in the plugin's panel, filling `workspace` and
//! `plugin` from the view's own identity. A plugin's backend has no way to them: its own
//! `automation.*` requests go through the plugin host, which answers three other methods
//! only ([`papote_core::automation::PluginAutomations`]).
//!
//! A hash that is not the automation's now is `-32002` with
//! `ConflictData { reason: "changed-since-shown" }`; a key the plugin does not list `-32001`;
//! bad params `-32602`.
//!
//! Also here: how the server wires the core's [`Automations`] to the plugin host and the
//! engine ([`wire`]).

use crate::error_data::data;
use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use async_trait::async_trait;
use papote_core::automation::{
    AutomationAgents, AutomationError, AutomationRef, AutomationState, AutomationStore, Automations,
};
use papote_core::conflict::{ConflictData, ConflictReason};
use papote_core::engine::Engine;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::names::PluginId;
use papote_plugin_host::Host;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock, Weak};
use ts_rs::TS;

/// `automation.approve` and `automation.runNow` params: the automation, and the hash the
/// panel showed when the person pressed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AutomationApproveParams {
    /// The workspace (the view's).
    pub workspace: WorkspaceSlug,
    /// The plugin's id (the view's).
    pub plugin: String,
    /// The automation's key there.
    pub key: String,
    /// `AutomationState.hash` as the panel showed it: approved only if it still is the one
    /// the core holds.
    pub hash: String,
}

/// `automation.approve` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AutomationApproveResult {
    /// The automation's state now: approved.
    pub state: AutomationState,
}

/// `automation.runNow` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AutomationRunNowResult {
    /// The automation's state now: approved.
    pub state: AutomationState,
    /// Whether a run started; `false` when one was going already.
    pub started: bool,
}

/// `automation.revoke` params: **Turn off on this computer**. Answered `{}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AutomationRevokeParams {
    /// The workspace (the view's).
    pub workspace: WorkspaceSlug,
    /// The plugin's id (the view's).
    pub plugin: String,
    /// The automation's key there.
    pub key: String,
}

impl From<AutomationError> for RpcError {
    fn from(e: AutomationError) -> Self {
        let (code, data) = match &e {
            AutomationError::Invalid(_) => (codes::INVALID_PARAMS, None),
            AutomationError::Unknown(_) => (codes::NOT_FOUND, None),
            AutomationError::ChangedSinceShown => (
                codes::CONFLICT,
                data(&ConflictData {
                    reason: ConflictReason::ChangedSinceShown,
                }),
            ),
            AutomationError::NoMethod(_) => (codes::METHOD_NOT_FOUND, None),
            AutomationError::Unavailable(_) => (codes::CONFLICT, None),
            AutomationError::Store(_) => (codes::INTERNAL, None),
        };
        RpcError {
            code,
            message: e.to_string(),
            data,
        }
    }
}

/// The automation the params name; a plugin id that is none is `-32602`.
fn reference(
    workspace: WorkspaceSlug,
    plugin: &str,
    key: String,
) -> Result<AutomationRef, RpcError> {
    let plugin = PluginId::parse(plugin).map_err(|e| RpcError::new(codes::INVALID_PARAMS, e))?;
    Ok(AutomationRef {
        workspace,
        plugin,
        key,
    })
}

/// `automation.approve`.
pub(crate) async fn approve(automations: &Automations, params: Value) -> Result<Value, RpcError> {
    let p: AutomationApproveParams = parse_params(params)?;
    let at = reference(p.workspace, &p.plugin, p.key)?;
    let state = automations.approve(&at, &p.hash).await?;
    to_json(&AutomationApproveResult { state })
}

/// `automation.runNow`.
pub(crate) async fn run_now(automations: &Automations, params: Value) -> Result<Value, RpcError> {
    let p: AutomationApproveParams = parse_params(params)?;
    let at = reference(p.workspace, &p.plugin, p.key)?;
    let (state, started) = automations.run_now(&at, &p.hash).await?;
    to_json(&AutomationRunNowResult { state, started })
}

/// `automation.revoke`.
pub(crate) async fn revoke(automations: &Automations, params: Value) -> Result<Value, RpcError> {
    let p: AutomationRevokeParams = parse_params(params)?;
    let at = reference(p.workspace, &p.plugin, p.key)?;
    automations.revoke(&at).await?;
    Ok(json!({}))
}

impl App {
    /// The person's `automation.*` methods; `None` for another method, a plugin's own
    /// (`automation.sync`, `automation.state`, `automation.stop`) included: those are answered
    /// to a plugin's backend by the plugin host, never to the shell.
    pub(crate) async fn call_automation_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "automation.approve" => approve(&self.automations, params).await,
            "automation.runNow" => run_now(&self.automations, params).await,
            "automation.revoke" => revoke(&self.automations, params).await,
            _ => return None,
        })
    }
}

/// The engine as what knows a workspace's agents, bound once it exists (the automations are
/// made before it, with the plugin host); held weakly.
#[derive(Default)]
pub(crate) struct EngineAgents(OnceLock<Weak<Engine>>);

impl EngineAgents {
    /// Binds `engine`; a second bind is ignored.
    pub(crate) fn bind(&self, engine: &Arc<Engine>) {
        let _ = self.0.set(Arc::downgrade(engine));
    }
}

#[async_trait]
impl AutomationAgents for EngineAgents {
    /// The agents loaded in `ws`, as the chip offers them: a file that did not load is none.
    async fn agent_names(&self, ws: &WorkspaceSlug) -> Option<BTreeSet<String>> {
        let engine = self.0.get().and_then(Weak::upgrade)?;
        let snapshot = engine.agents_snapshot(ws).await.ok()?;
        let loaded = snapshot.agents.into_iter().filter(|a| a.problem.is_none());
        Some(loaded.map(|a| a.name).collect())
    }
}

/// The core's automations as wired by [`wire`].
pub(crate) struct Wired {
    /// The service: the methods' state, and what the host answers plugins from.
    pub service: Arc<Automations>,
    /// Where the engine is bound once it exists.
    pub agents: Arc<EngineAgents>,
    /// The store the service is over, for the scheduler.
    pub store: Arc<dyn AutomationStore>,
}

/// The core's automations over `store`, reaching plugins through `host` and answering its
/// runners' `automation.*`. The scheduler and the unattended run are bound to the service
/// once the engine exists ([`Wired::bind`]); until then nothing runs.
pub(crate) fn wire(host: &Host, store: Arc<dyn AutomationStore>) -> Wired {
    let agents = Arc::new(EngineAgents::default());
    let backend = host.automation_backend();
    let service = Arc::new(Automations::new(store.clone(), agents.clone(), backend));
    host.set_automations(service.clone());
    Wired {
        service,
        agents,
        store,
    }
}

#[cfg(test)]
#[path = "automation_methods_tests.rs"]
mod tests;
