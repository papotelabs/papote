//! The wire names of the `automation.*` family and the ports the [`super::Automations`]
//! service talks through: the plugin host asking for a plugin ([`PluginAutomations`]), the
//! plugin's backend ([`AutomationBackend`]), the workspace's agents ([`AutomationAgents`]), and
//! the two seams the scheduler and the unattended run fill in ([`RunStarter`],
//! [`RunStopper`]).

use super::{Automation, AutomationRef, AutomationRun, RunFacts};
use crate::ids::{ConversationId, RunId, WorkspaceSlug};
use crate::plugin::names::PluginId;
use crate::store::StoreError;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use ts_rs::TS;

/// The prefix of the family: what the runner's `automation` import relays.
pub const AUTOMATION_PREFIX: &str = "automation.";
/// From a plugin's backend: its whole list, `{ automations }` → `{ states, refused? }`.
pub const AUTOMATION_SYNC: &str = "automation.sync";
/// From a plugin's backend: `{ keys? }` → `{ states }`.
pub const AUTOMATION_STATE: &str = "automation.state";
/// From a plugin's backend: `{ key }` → `{ stopped }`.
pub const AUTOMATION_STOP: &str = "automation.stop";
/// To a plugin's backend, a request: [`AutomationFinished`] → `{ written: true }` or
/// `{ error }`. Its `hash` is the approval hash of the definition the run used: when the
/// plugin's entry for the key no longer has it (edited, made manual, removed during the run),
/// the output is stale and the plugin drops it, answering `{ written: true, dropped: true }`;
/// a request with no `hash` has its output kept.
pub const AUTOMATION_FINISHED: &str = "automation.finished";
/// To a plugin's backend, a notification: `{ states }` after each change of them.
pub const AUTOMATION_CHANGED: &str = "automation.changed";
/// To a plugin's backend, a request right before a run is launched: `{ key }` →
/// `{ automation: <the entry as automation.sync sends it> | null }`, read from its file now.
pub const AUTOMATION_CURRENT: &str = "automation.current";

/// The JSON-RPC code of an entry of `automation.sync` refused alone.
pub const ENTRY_REFUSED_CODE: i32 = -32602;

/// Why an `automation.*` request or method was not done.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AutomationError {
    /// The params do not fit (`-32602`).
    #[error("{0}")]
    Invalid(String),
    /// The plugin lists no automation of that key in the workspace.
    #[error("no automation {0:?} is listed by this plugin in this workspace")]
    Unknown(String),
    /// The person approved from a panel showing another automation than the core holds.
    #[error("changed since shown: the automation is not the one this panel showed")]
    ChangedSinceShown,
    /// Not a method of the family (`-32601`).
    #[error("the core answers no {0:?}")]
    NoMethod(String),
    /// It could not be done now (no automations in this Papote, a run that could not start).
    #[error("{0}")]
    Unavailable(String),
    /// The store failed.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// One entry of `automation.sync` refused alone, in the answer's `refused`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AutomationRefused {
    /// The entry's place in the list sent, from 0.
    #[ts(type = "number")]
    pub index: usize,
    /// Its key, when it had a readable one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub key: Option<String>,
    /// Always `-32602` (`ENTRY_REFUSED_CODE`): the entry's params do not fit.
    pub code: i32,
    /// The refusal's stable name: `prompt`, `trigger`, `unknown-agent`, `key`, `too-many` or
    /// `malformed`.
    pub reason: String,
    /// The same in words, for the person.
    pub message: String,
}

/// The params of [`AUTOMATION_FINISHED`]: how a run ended, for the plugin to write its output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AutomationFinished {
    /// The automation's key.
    pub key: String,
    /// The run.
    pub run: RunId,
    /// The run's conversation.
    pub conversation: ConversationId,
    /// Whether it gave an output.
    pub ok: bool,
    /// The output (the agent's last message), when `ok`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    /// Why it failed, for the person, when not `ok`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
    /// The approval hash ([`super::Automation::hash`]) of the definition the run was launched
    /// with: a plugin whose automation changed since drops the output. Absent from a core
    /// that does not say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub hash: Option<String>,
}

/// What the plugin host asks the core for a plugin's `automation.*` requests, once it has
/// checked the plugin's grant. The plugin and its workspace are the host's to say, never the
/// plugin's. [`super::Automations`] implements it; the server binds it to the host.
#[async_trait]
pub trait PluginAutomations: Send + Sync {
    /// Answers `method` ([`AUTOMATION_SYNC`], [`AUTOMATION_STATE`], [`AUTOMATION_STOP`]) with
    /// the plugin's own `params`. Any other method is [`AutomationError::NoMethod`]: what the
    /// person alone may do (approve, run now, revoke) is never answered here.
    async fn request(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        method: &str,
        params: Value,
    ) -> Result<Value, AutomationError>;
}

/// No automations: what a host answers until the server binds the service (tests, tools).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoAutomations;

#[async_trait]
impl PluginAutomations for NoAutomations {
    async fn request(
        &self,
        _ws: &WorkspaceSlug,
        _plugin: &PluginId,
        _method: &str,
        _params: Value,
    ) -> Result<Value, AutomationError> {
        Err(AutomationError::Unavailable(
            "this Papote runs no automations".into(),
        ))
    }
}

/// The core's way to the backend of the plugin that lists an automation. The plugin host
/// implements it.
#[async_trait]
pub trait AutomationBackend: Send + Sync {
    /// Sends the backend of `plugin` in `ws` the request [`AUTOMATION_FINISHED`] with
    /// `params`, starting it when it is idle; its result, or why there is none.
    async fn finished(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        params: Value,
    ) -> Result<Value, String>;

    /// Sends the running backend of `plugin` in `ws` the notification [`AUTOMATION_CHANGED`]
    /// with `params`; nothing when it does not run, since it asks the states when it starts.
    fn changed(&self, ws: &WorkspaceSlug, plugin: &PluginId, params: Value);

    /// Starts the backend of `plugin` in `ws` when it is idle, so it lists its automations
    /// (`automation.sync`) without a view having opened: the scheduler asks at the server's
    /// start, for each plugin granted `capability:automation`. The default starts nothing.
    async fn wake(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Result<(), String> {
        let _ = (ws, plugin);
        Ok(())
    }

    /// Sends the backend of `plugin` in `ws` the request [`AUTOMATION_CURRENT`] for `key`,
    /// starting it when it is idle, and answers its whole result (`{ automation }`), or why
    /// there is none: what its file holds now, checked right before a run is launched. The
    /// default cannot ask, which refuses every launch.
    async fn current(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        key: &str,
    ) -> Result<Value, String> {
        let _ = (ws, plugin, key);
        Err("this Papote cannot ask a plugin for its current automation".to_owned())
    }
}

/// The agents a workspace has now, for an entry's `agent` to be checked against.
#[async_trait]
pub trait AutomationAgents: Send + Sync {
    /// The names of the agents loaded in `ws` (`assistant`, `wiki.writer`); `None` when they
    /// cannot be read (no such workspace, the core stopping).
    async fn agent_names(&self, ws: &WorkspaceSlug) -> Option<BTreeSet<String>>;
}

/// The seam of the scheduler (slice 1c, over the unattended run of 1d): what **Run now** and
/// a due trigger start a run through. It owns the places (`automationConcurrency`) and the
/// blocked reasons.
#[async_trait]
pub trait RunStarter: Send + Sync {
    /// Starts a run of `automation` now, the caller having seen none going. `true` once the
    /// run is recorded as started, and also when it waits for a place and starts later;
    /// `false` when it did not start one after all (one started or waits already); `Err`
    /// with why it cannot run.
    async fn start_run(&self, at: &AutomationRef, automation: &Automation) -> Result<bool, String>;

    /// [`RunStarter::start_run`] for the approval that was standing at `generation`
    /// ([`RunStarter::approval_generation`]): a run the person asked for under an approval
    /// turned off since, the same definition approved again notwithstanding, never starts.
    /// The default knows no generations and starts it as `start_run` does.
    async fn start_run_of(
        &self,
        at: &AutomationRef,
        automation: &Automation,
        generation: u64,
    ) -> Result<bool, String> {
        let _ = generation;
        self.start_run(at, automation).await
    }

    /// How many times `at` was turned off (or approved anew) since the server started: what
    /// an approval's press is tied to. The default is always 0.
    fn approval_generation(&self, at: &AutomationRef) -> u64 {
        let _ = at;
        0
    }

    /// `at` was approved where no approval of its definition stood (a first approval, another
    /// definition approved): its due times start from now, never from a schedule an earlier
    /// definition left. The default does nothing.
    async fn approved_anew(&self, at: &AutomationRef) {
        let _ = at;
    }

    /// The automations `plugin` lists in `ws`, or their approvals, changed (a sync, an
    /// approval): the scheduler sets their due times before the states are answered. The
    /// first time it is told of a plugin since the server started, it also starts what came
    /// due while Papote was closed and the **At Papote start** ones. The default does nothing.
    async fn review(&self, ws: &WorkspaceSlug, plugin: &PluginId) {
        let _ = (ws, plugin);
    }

    /// The store dropped the approval, runs and schedule of `at` (a revoke, a key no longer
    /// listed): the scheduler forgets what it kept of its schedule, a schedule it could not
    /// write included, so an approval given again, even of the same definition, starts from
    /// then. The default does nothing.
    async fn revoked(&self, at: &AutomationRef) {
        let _ = at;
    }

    /// What is known of where the automations of `plugin` in `ws` would run, for the states'
    /// `blocked`. The default knows nothing: only the agent is then judged, by the service.
    async fn run_facts(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Option<RunFacts> {
        let _ = (ws, plugin);
        None
    }
}

/// No scheduler yet: nothing starts.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoRunStarter;

#[async_trait]
impl RunStarter for NoRunStarter {
    async fn start_run(&self, _: &AutomationRef, _: &Automation) -> Result<bool, String> {
        Ok(false)
    }
}

/// The seam of the unattended run (slice 1d): the turns going on, which `automation.stop`, a
/// revoke and a key no longer listed end.
#[async_trait]
pub trait RunStopper: Send + Sync {
    /// Stops the run of `at` going on and waits for it to end (its launcher returns
    /// `Stopped`); `false` when none was running. Whoever launched it then records that end
    /// and tells the plugin: that is not waited for, since the plugin asking for the stop
    /// cannot answer `automation.finished` while it waits for its own request.
    async fn stop_run(&self, at: &AutomationRef) -> bool;

    /// Disposes of the conversations of `runs`, which the store no longer holds (a revoke, a
    /// key no longer listed, a purge, a plugin removed, a workspace deleted), a turn still
    /// going there stopped first. Answers the conversations now gone, disposed of or gone
    /// already; one left out keeps its cleanup marker and is tried again. The default keeps
    /// them all.
    async fn forget_runs(&self, runs: &[AutomationRun]) -> Vec<ConversationId> {
        let _ = runs;
        Vec::new()
    }
}

/// No run can be going on yet: nothing to stop.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoRunStopper;

#[async_trait]
impl RunStopper for NoRunStopper {
    async fn stop_run(&self, _: &AutomationRef) -> bool {
        false
    }
}
