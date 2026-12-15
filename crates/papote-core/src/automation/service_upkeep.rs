//! What keeps the automations right between a plugin's requests and the person's presses:
//! the cleanup of removed runs' conversations, tried again until they are gone; what happens
//! when a plugin leaves a workspace or a workspace is deleted; the states told again when what
//! holds a run back changed; and the check, right before a launch, that the plugin's file
//! still holds the definition the person approved.

use super::Automations;
use crate::automation::check_list;
use crate::automation::{Automation, AutomationError, AutomationRef, RunFacts};
use crate::ids::WorkspaceSlug;
use crate::plugin::names::PluginId;
use futures_util::lock::{Mutex as AsyncMutex, OwnedMutexGuard};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The lock of each plugin's automations in each workspace held so far.
pub(super) type Holds = Mutex<HashMap<(WorkspaceSlug, PluginId), Arc<AsyncMutex<()>>>>;

/// The lock of `plugin` in `ws` among `holds`, held; let go on drop.
async fn lock_of(holds: &Holds, ws: &WorkspaceSlug, plugin: &PluginId) -> OwnedMutexGuard<()> {
    let lock = {
        let mut held = holds.lock().unwrap_or_else(|p| p.into_inner());
        held.entry((ws.clone(), plugin.clone()))
            .or_default()
            .clone()
    };
    lock.lock_owned().await
}

/// One plugin's states to tell, with the facts they are to be told under, if read already.
pub type ToTell = ((WorkspaceSlug, PluginId), Option<RunFacts>);

impl Automations {
    /// Holds the automations of `plugin` in `ws` for one change, waiting while another holds
    /// them: a sync, the person's approval and revoke, the plugin's removal. An approval read
    /// against a list a sync then changes, or a plugin then removed, would otherwise write an
    /// approval the removal already took away, standing again for the same definition listed
    /// later. Let go on drop.
    pub(super) async fn hold(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> OwnedMutexGuard<()> {
        lock_of(&self.held, ws, plugin).await
    }

    /// Holds the telling of the states of `plugin` in `ws`: a reading of them and its sending,
    /// or a write of an approval. An approval taken away while states read before are on their
    /// way would otherwise be told approved again after its revoke was told. Never held while a
    /// run is stopped, which may itself tell.
    pub(super) async fn telling(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
    ) -> OwnedMutexGuard<()> {
        lock_of(&self.telling, ws, plugin).await
    }

    /// Takes away, under [`Automations::hold`], what is left of `plugin` in `ws` once it is
    /// gone: its list, the scheduler's work for each automation it listed (a job waiting
    /// never runs under an approval given again after the plugin is added again), and the
    /// approvals the store still holds: one an approval going on wrote after the store dropped
    /// the plugin's rows. Their runs go to the cleanup as a removal's do.
    async fn forget_plugin(&self, ws: &WorkspaceSlug, plugin: &PluginId) {
        let _hold = self.hold(ws, plugin).await;
        let pair = (ws.clone(), plugin.clone());
        let listed = self
            .listed
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&pair);
        let at = |key: String| AutomationRef {
            workspace: ws.clone(),
            plugin: plugin.clone(),
            key,
        };
        for automation in listed.unwrap_or_default() {
            self.starter().revoked(&at(automation.key)).await;
        }
        let keys = match self.store.automation_approvals(ws, plugin).await {
            Ok(approvals) => approvals.into_keys().collect::<Vec<_>>(),
            Err(e) => {
                eprintln!("papote-core: automations: the approvals of {plugin} in {ws}: {e}");
                return;
            }
        };
        let mut removed = Vec::new();
        {
            let _telling = self.telling(ws, plugin).await;
            for key in keys {
                let at = at(key);
                match self.store.revoke_automation(&at).await {
                    Ok(runs) => removed.extend(runs),
                    Err(e) => eprintln!("papote-core: automations: {} not revoked: {e}", at.key),
                }
            }
        }
        if !removed.is_empty() {
            self.forget_runs(&removed).await;
        }
    }

    /// Disposes of the conversations of every run the store removed and still marks
    /// ([`crate::automation::AutomationStore::automation_cleanups`]): a cleanup a failure or a
    /// closed Papote cut off. Each disposed of is unmarked; the others wait for the next call.
    /// Answers how many are left. The server calls it at the scheduler's start and on its
    /// timer.
    pub async fn clean_up(&self) -> usize {
        let marked = match self.store.automation_cleanups().await {
            Ok(marked) => marked,
            Err(e) => {
                eprintln!("papote-core: automations: the runs to clean up cannot be read: {e}");
                return 0;
            }
        };
        if marked.is_empty() {
            return 0;
        }
        self.forget_runs(&marked).await;
        self.store
            .automation_cleanups()
            .await
            .map_or(marked.len(), |left| left.len())
    }

    /// `plugin` left the added list of `ws` (the store dropped its automations' rows, marking
    /// their runs): what is left of it is forgotten ([`Automations::forget_plugin`]), and its
    /// runs' conversations disposed of, a run still going stopped first.
    pub async fn plugin_removed(&self, ws: &WorkspaceSlug, plugin: &PluginId) {
        self.forget_plugin(ws, plugin).await;
        self.clean_up().await;
    }

    /// Workspace `ws` was deleted (the store dropped its automations' rows, marking their
    /// runs): what is left of each plugin of it is forgotten, and its runs' conversations
    /// disposed of.
    pub async fn workspace_deleted(&self, ws: &WorkspaceSlug) {
        let plugins: Vec<PluginId> = self
            .listed_pairs()
            .into_iter()
            .filter(|(listed_in, _)| listed_in == ws)
            .map(|(_, plugin)| plugin)
            .collect();
        for plugin in &plugins {
            self.forget_plugin(ws, plugin).await;
        }
        self.clean_up().await;
    }

    /// What holds a run back changed outside a sync (a provider configured or removed, an
    /// agent added or gone, a plugin's grant): every plugin that listed automations is told
    /// their states again, so a panel's "Cannot run" follows. Answers those whose states could
    /// not be read, so were not told: the caller tells them later ([`Automations::tell_states`]).
    pub async fn facts_changed(&self) -> Vec<(WorkspaceSlug, PluginId)> {
        self.tell_states(&self.listed_pairs()).await
    }

    /// Tells each plugin of `pairs`, in its workspace, the states of the automations it lists
    /// (none to one that lists none). Answers those whose states could not be read, untold.
    pub async fn tell_states(
        &self,
        pairs: &[(WorkspaceSlug, PluginId)],
    ) -> Vec<(WorkspaceSlug, PluginId)> {
        let given: Vec<ToTell> = pairs.iter().map(|pair| (pair.clone(), None)).collect();
        self.tell_states_under(&given).await
    }

    /// [`Automations::tell_states`], each plugin's states read under the facts given with it
    /// when there are, so what is told is what the caller compared: the scheduler keeps the
    /// facts it read, and a later reading of them would not tell what it believes was told.
    pub async fn tell_states_under(&self, given: &[ToTell]) -> Vec<(WorkspaceSlug, PluginId)> {
        let mut untold = Vec::new();
        for ((ws, plugin), facts) in given {
            let _telling = self.telling(ws, plugin).await;
            match self.states_under(ws, plugin, None, facts.clone()).await {
                Ok(states) if !states.is_empty() => self.tell(ws, plugin, &states),
                Ok(_) => {}
                Err(e) => {
                    eprintln!("papote-core: automation.changed of {plugin} in {ws} not sent: {e}");
                    untold.push((ws.clone(), plugin.clone()));
                }
            }
        }
        untold
    }

    /// `plugin` in `ws` could not be told its states (`why`): kept for
    /// [`Automations::take_untold`].
    pub(super) fn keep_untold(&self, ws: &WorkspaceSlug, plugin: &PluginId, why: &AutomationError) {
        eprintln!(
            "papote-core: automation.changed of {plugin} in {ws} not sent (told later): {why}"
        );
        self.untold
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert((ws.clone(), plugin.clone()));
    }

    /// The plugins whose states could not be told since the last call, emptied: the caller
    /// tells them again ([`Automations::tell_states`]) and keeps those still failing. A plugin
    /// listed here is told all of its states, so a change the failure hid is not lost.
    pub fn take_untold(&self) -> Vec<(WorkspaceSlug, PluginId)> {
        let mut untold = self.untold.lock().unwrap_or_else(|p| p.into_inner());
        std::mem::take(&mut *untold).into_iter().collect()
    }

    /// The automation `at` as its plugin's file holds it now (`automation.current`), read
    /// as untrusted like an entry of `automation.sync`: `None` when the plugin lists it no
    /// more; `Err` when the plugin could not be asked or answered something else.
    pub async fn current(&self, at: &AutomationRef) -> Result<Option<Automation>, String> {
        let answer = self
            .backend
            .current(&at.workspace, &at.plugin, &at.key)
            .await?;
        let entry = match answer.as_object().map(|o| o.get("automation")) {
            Some(Some(Value::Null)) => return Ok(None),
            Some(Some(entry)) => entry,
            _ => return Err("the plugin answered no `automation`".to_owned()),
        };
        // The agent is the scheduler's to judge (`blocked`); here only the definition counts.
        let read = check_list(std::slice::from_ref(entry), &|_| true).pop();
        match read {
            Some(Ok(automation)) if automation.key == at.key => Ok(Some(automation)),
            Some(Ok(other)) => Err(format!(
                "the plugin answered for {:?}, not {:?}",
                other.key, at.key
            )),
            Some(Err(refusal)) => Err(refusal.to_string()),
            None => Err("the plugin answered no `automation`".to_owned()),
        }
    }

    /// Right before a run of `at` is launched: `Ok` only when the plugin's file holds now the
    /// automation whose hash is `approved`, else why the run must not start. A teammate's edit
    /// the core has not been synced yet stops the old prompt from running.
    pub async fn still_current(&self, at: &AutomationRef, approved: &str) -> Result<(), String> {
        match self.current(at).await? {
            Some(automation) if automation.hash() == approved => Ok(()),
            Some(_) => Err("the automation changed since it was approved".to_owned()),
            None => Err("the plugin no longer lists the automation".to_owned()),
        }
    }
}
