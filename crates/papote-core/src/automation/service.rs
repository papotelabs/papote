//! [`Automations`]: what the core does with the automations plugins list (wiki: Automated
//! notes › The host capability and the server's methods).
//!
//! Two callers, two sets of methods, never mixed:
//! - **a plugin's backend**, through the plugin host ([`PluginAutomations`]): [`sync`], the
//!   states, [`stop`]. None of them approves anything;
//! - **the person**, through the server's methods the shell sends within a press:
//!   [`approve`], [`run_now`], [`revoke`].
//!
//! The list a plugin synced is kept in memory, per workspace and plugin: it is what an
//! approval is checked against (a panel showing an older automation approves nothing), and a
//! plugin syncs again whenever it starts. The approvals, runs and schedule are the store's.
//!
//! [`sync`]: Automations::sync
//! [`stop`]: Automations::stop
//! [`approve`]: Automations::approve
//! [`run_now`]: Automations::run_now
//! [`revoke`]: Automations::revoke

use super::ports::{
    AUTOMATION_STATE, AUTOMATION_STOP, AUTOMATION_SYNC, AutomationAgents, AutomationBackend,
    AutomationError, AutomationFinished, AutomationRefused, ENTRY_REFUSED_CODE, NoRunStarter,
    NoRunStopper, PluginAutomations, RunStarter, RunStopper,
};
use super::{
    Automation, AutomationBlocked, AutomationBlockedReason, AutomationRef, AutomationRun,
    AutomationState, AutomationStore, check_list,
};
use crate::ids::WorkspaceSlug;
use crate::plugin::names::PluginId;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, RwLock};

/// What `automation.sync` answers: the states of the automations kept, and the entries
/// refused alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Synced {
    /// One per automation kept, in the list's order.
    pub states: Vec<AutomationState>,
    /// The entries refused, in the list's order; the others stand.
    pub refused: Vec<AutomationRefused>,
    /// The keys no longer listed, removed with their approval, runs and schedule.
    pub removed: Vec<String>,
}

/// The automations of every workspace and plugin. One per server.
pub struct Automations {
    store: Arc<dyn AutomationStore>,
    agents: Arc<dyn AutomationAgents>,
    backend: Arc<dyn AutomationBackend>,
    starter: RwLock<Arc<dyn RunStarter>>,
    stopper: RwLock<Arc<dyn RunStopper>>,
    /// The valid entries of each plugin's last `automation.sync`, in its order.
    listed: Mutex<HashMap<(WorkspaceSlug, PluginId), Vec<Automation>>>,
}

impl Automations {
    /// Over `store`, checking agents against `agents` and reaching plugins through `backend`.
    /// Nothing starts and nothing is stopped until [`Automations::set_run_starter`] and
    /// [`Automations::set_run_stopper`] are given the scheduler and the unattended run.
    pub fn new(
        store: Arc<dyn AutomationStore>,
        agents: Arc<dyn AutomationAgents>,
        backend: Arc<dyn AutomationBackend>,
    ) -> Self {
        Self {
            store,
            agents,
            backend,
            starter: RwLock::new(Arc::new(NoRunStarter)),
            stopper: RwLock::new(Arc::new(NoRunStopper)),
            listed: Mutex::default(),
        }
    }

    /// Binds what starts a run (the scheduler).
    pub fn set_run_starter(&self, starter: Arc<dyn RunStarter>) {
        *self.starter.write().unwrap_or_else(|p| p.into_inner()) = starter;
    }

    /// Binds what stops a run going on (the unattended run).
    pub fn set_run_stopper(&self, stopper: Arc<dyn RunStopper>) {
        *self.stopper.write().unwrap_or_else(|p| p.into_inner()) = stopper;
    }

    fn starter(&self) -> Arc<dyn RunStarter> {
        self.starter
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    fn stopper(&self) -> Arc<dyn RunStopper> {
        self.stopper
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// The automations `plugin` lists in `ws`, as last synced.
    pub fn listed_by(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Vec<Automation> {
        let listed = self.listed.lock().unwrap_or_else(|p| p.into_inner());
        listed
            .get(&(ws.clone(), plugin.clone()))
            .cloned()
            .unwrap_or_default()
    }

    /// Every workspace and plugin that listed automations since the server started, for the
    /// scheduler to look at.
    pub fn listed_pairs(&self) -> Vec<(WorkspaceSlug, PluginId)> {
        let listed = self.listed.lock().unwrap_or_else(|p| p.into_inner());
        listed.keys().cloned().collect()
    }

    /// Starts the idle backend of `plugin` in `ws`, so it lists its automations
    /// ([`AutomationBackend::wake`]).
    pub async fn wake(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Result<(), String> {
        self.backend.wake(ws, plugin).await
    }

    /// Disposes of the conversations of `runs`, which the scheduler purged from the store
    /// ([`RunStopper::forget_runs`]).
    pub async fn forget_runs(&self, runs: &[AutomationRun]) {
        self.stopper().forget_runs(runs).await;
    }

    /// The automation `at` names, as last synced: what an approval names and a run sends.
    pub fn listed(&self, at: &AutomationRef) -> Option<Automation> {
        self.listed_by(&at.workspace, &at.plugin)
            .into_iter()
            .find(|a| a.key == at.key)
    }

    /// `automation.sync`: `entries` is the whole list of `plugin` in `ws`, each read and
    /// checked alone ([`check_list`]). The valid ones replace the list held; a key that is
    /// listed no more (neither kept nor refused) is removed with its approval, runs and
    /// schedule, its run stopped first. A refused entry's key keeps its approval, which
    /// stands for nothing until an entry with the approved hash is listed again. Never
    /// approves. Refused whole, with nothing changed, when the workspace's agents cannot be
    /// read: a list could not be told from one naming agents that are gone.
    pub async fn sync(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        entries: &[Value],
    ) -> Result<Synced, AutomationError> {
        let names = self.agents.agent_names(ws).await.ok_or_else(|| {
            AutomationError::Unavailable(format!("the agents of workspace {ws} cannot be read"))
        })?;
        let before = self.states(ws, plugin, None).await?;
        let mut named = BTreeSet::new();
        let (mut kept, mut refused) = (Vec::new(), Vec::new());
        let checked = check_list(entries, &|agent| names.contains(agent));
        for (index, (entry, verdict)) in entries.iter().zip(checked).enumerate() {
            let key = entry.get("key").and_then(Value::as_str).map(str::to_owned);
            named.extend(key.clone());
            match verdict {
                Ok(automation) => kept.push(automation),
                Err(refusal) => refused.push(AutomationRefused {
                    index,
                    key,
                    code: ENTRY_REFUSED_CODE,
                    reason: refusal.name().to_owned(),
                    message: refusal.to_string(),
                }),
            }
        }
        // What was known of this plugin here: the list held, and what the store kept from
        // before a restart.
        let mut known: BTreeSet<String> = self
            .listed_by(ws, plugin)
            .into_iter()
            .map(|a| a.key)
            .collect();
        known.extend(
            self.store
                .automation_approvals(ws, plugin)
                .await?
                .into_keys(),
        );
        known.extend(
            self.store
                .automation_schedules(ws, plugin)
                .await?
                .into_keys(),
        );
        let removed: Vec<String> = known.difference(&named).cloned().collect();
        for key in &removed {
            self.remove(&reference(ws, plugin, key)).await?;
        }
        self.listed
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert((ws.clone(), plugin.clone()), kept);
        self.starter().review(ws, plugin).await;
        let states = self.states(ws, plugin, None).await?;
        if states != before {
            self.tell(ws, plugin, &states);
        }
        Ok(Synced {
            states,
            refused,
            removed,
        })
    }

    /// `automation.state`: the state of each automation `plugin` lists in `ws`, in the
    /// list's order; with `keys`, only those (a key not listed has no state).
    pub async fn states(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        keys: Option<&[String]>,
    ) -> Result<Vec<AutomationState>, AutomationError> {
        let listed: Vec<Automation> = self
            .listed_by(ws, plugin)
            .into_iter()
            .filter(|a| keys.is_none_or(|keys| keys.contains(&a.key)))
            .collect();
        if listed.is_empty() {
            return Ok(Vec::new());
        }
        let approvals = self.store.automation_approvals(ws, plugin).await?;
        let schedules = self.store.automation_schedules(ws, plugin).await?;
        // Where they would run, as the scheduler finds it now; without a scheduler, only the
        // agents: one removed since the sync holds its automations back.
        let facts = self.starter().run_facts(ws, plugin).await;
        let names = match facts {
            Some(_) => None,
            None => self.agents.agent_names(ws).await,
        };
        let mut states = Vec::with_capacity(listed.len());
        for automation in &listed {
            let at = reference(ws, plugin, &automation.key);
            let runs = self.store.automation_runs(&at).await?;
            let gone = names
                .as_ref()
                .is_some_and(|n| !n.contains(&automation.agent));
            let blocked = match &facts {
                Some(facts) => facts.blocked(automation),
                None => gone.then(|| AutomationBlocked {
                    reason: AutomationBlockedReason::UnknownAgent,
                    name: Some(automation.agent.clone()),
                }),
            };
            states.push(AutomationState::of(
                automation,
                approvals.get(&automation.key).map(String::as_str),
                &runs,
                schedules.get(&automation.key),
                blocked,
            ));
        }
        Ok(states)
    }

    /// The state of the one automation `at`, which must be listed.
    async fn state(&self, at: &AutomationRef) -> Result<AutomationState, AutomationError> {
        let keys = [at.key.clone()];
        let states = self.states(&at.workspace, &at.plugin, Some(&keys)).await?;
        states
            .into_iter()
            .next()
            .ok_or_else(|| AutomationError::Unknown(at.key.clone()))
    }

    /// `automation.stop`: stops the run of `at` going on, through the [`RunStopper`]; `false`
    /// when none was. Stopping needs no press. The run's end is told by whoever records it
    /// ([`Automations::notify_changed`]).
    pub async fn stop(&self, at: &AutomationRef) -> bool {
        self.stopper().stop_run(at).await
    }

    /// `automation.approve`, the person's: approves `at` on this computer, only when `shown`
    /// is the hash of the automation held now ([`AutomationError::ChangedSinceShown`]
    /// otherwise, nothing written). Its state after.
    pub async fn approve(
        &self,
        at: &AutomationRef,
        shown: &str,
    ) -> Result<AutomationState, AutomationError> {
        self.approve_listed(at, shown).await?;
        self.notify_changed(&at.workspace, &at.plugin, std::slice::from_ref(&at.key))
            .await;
        self.state(at).await
    }

    async fn approve_listed(
        &self,
        at: &AutomationRef,
        shown: &str,
    ) -> Result<Automation, AutomationError> {
        let automation = self
            .listed(at)
            .ok_or_else(|| AutomationError::Unknown(at.key.clone()))?;
        let current = automation.hash();
        if !self.store.approve_automation(at, shown, &current).await? {
            return Err(AutomationError::ChangedSinceShown);
        }
        // Approved: the scheduler gives it its first due time.
        self.starter().review(&at.workspace, &at.plugin).await;
        Ok(automation)
    }

    /// `automation.runNow`, the person's: approves as [`Automations::approve`] does, then
    /// asks the [`RunStarter`] for a run unless one is going. Its state after, and whether a
    /// run started.
    pub async fn run_now(
        &self,
        at: &AutomationRef,
        shown: &str,
    ) -> Result<(AutomationState, bool), AutomationError> {
        let automation = self.approve_listed(at, shown).await?;
        let runs = self.store.automation_runs(at).await?;
        let started = if runs.iter().any(|run| run.end.is_none()) {
            Ok(false)
        } else {
            self.starter().start_run(at, &automation).await
        };
        // The approval stands, and is told, even when the run could not start.
        self.notify_changed(&at.workspace, &at.plugin, std::slice::from_ref(&at.key))
            .await;
        let started = started.map_err(AutomationError::Unavailable)?;
        Ok((self.state(at).await?, started))
    }

    /// `automation.revoke`, the person's **Turn off on this computer**: removes the approval
    /// of `at`, its runs and its schedule, its run stopped first. The automation stays
    /// listed, not approved. One not listed is revoked all the same.
    pub async fn revoke(&self, at: &AutomationRef) -> Result<(), AutomationError> {
        self.remove(at).await?;
        self.notify_changed(&at.workspace, &at.plugin, std::slice::from_ref(&at.key))
            .await;
        Ok(())
    }

    /// Stops the run of `at`, removes what the store keeps of it and hands the removed runs
    /// to the [`RunStopper`], which disposes of their conversations.
    async fn remove(&self, at: &AutomationRef) -> Result<(), AutomationError> {
        let stopper = self.stopper();
        stopper.stop_run(at).await;
        let runs = self.store.revoke_automation(at).await?;
        if !runs.is_empty() {
            stopper.forget_runs(&runs).await;
        }
        Ok(())
    }

    /// Sends the plugin `automation.changed` with the states of `keys` now: call it after
    /// each change of them (a run recorded as started or ended, a schedule moved). Keys no
    /// longer listed have no state; nothing is sent when none is left.
    pub async fn notify_changed(&self, ws: &WorkspaceSlug, plugin: &PluginId, keys: &[String]) {
        match self.states(ws, plugin, Some(keys)).await {
            Ok(states) if !states.is_empty() => self.tell(ws, plugin, &states),
            Ok(_) => {}
            Err(e) => {
                eprintln!("papote-core: automation.changed of {plugin} in {ws} not sent: {e}")
            }
        }
    }

    fn tell(&self, ws: &WorkspaceSlug, plugin: &PluginId, states: &[AutomationState]) {
        self.backend
            .changed(ws, plugin, json!({ "states": states }));
    }

    /// Sends the plugin `automation.finished` for a run that ended (its backend started when
    /// idle) and reads its answer: `Ok` once it wrote the output (`{ written: true }`), else
    /// its `{ error }` or why it gave no answer. The run's end is the caller's to record.
    pub async fn finished(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        finished: &AutomationFinished,
    ) -> Result<(), String> {
        let params = serde_json::to_value(finished).map_err(|e| e.to_string())?;
        let answer = self.backend.finished(ws, plugin, params).await?;
        if answer.get("written").and_then(Value::as_bool) == Some(true) {
            return Ok(());
        }
        Err(match answer.get("error") {
            Some(Value::String(error)) => error.clone(),
            Some(error) if !error.is_null() => error.to_string(),
            _ => "the plugin answered neither `written` nor an `error`".to_owned(),
        })
    }
}

fn reference(ws: &WorkspaceSlug, plugin: &PluginId, key: &str) -> AutomationRef {
    AutomationRef {
        workspace: ws.clone(),
        plugin: plugin.clone(),
        key: key.to_owned(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SyncParams {
    automations: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StateParams {
    #[serde(default)]
    keys: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StopParams {
    key: String,
}

fn parse<T: serde::de::DeserializeOwned>(
    method: &str,
    params: Value,
) -> Result<T, AutomationError> {
    serde_json::from_value(params).map_err(|e| AutomationError::Invalid(format!("{method}: {e}")))
}

#[async_trait]
impl PluginAutomations for Automations {
    async fn request(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        method: &str,
        params: Value,
    ) -> Result<Value, AutomationError> {
        match method {
            AUTOMATION_SYNC => {
                let p: SyncParams = parse(method, params)?;
                let synced = self.sync(ws, plugin, &p.automations).await?;
                let mut answer = json!({ "states": synced.states });
                if !synced.refused.is_empty() {
                    answer["refused"] = json!(synced.refused);
                }
                Ok(answer)
            }
            AUTOMATION_STATE => {
                let p: StateParams = parse(method, params)?;
                let states = self.states(ws, plugin, p.keys.as_deref()).await?;
                Ok(json!({ "states": states }))
            }
            AUTOMATION_STOP => {
                let p: StopParams = parse(method, params)?;
                let stopped = self.stop(&reference(ws, plugin, &p.key)).await;
                Ok(json!({ "stopped": stopped }))
            }
            _ => Err(AutomationError::NoMethod(method.to_owned())),
        }
    }
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
