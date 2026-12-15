//! What the automations' scheduler reads of this server: why an automation cannot run at all
//! ([`EngineFacts`], from the engine's workspaces, plugins, agents and providers), this
//! computer's time zone ([`SystemZone`]), and how the scheduler is wired to them
//! ([`Wired::bind`]).

use crate::automation_methods::{EngineAgents, Wired};
use crate::automation_run::EngineRuns;
use crate::automation_scheduler::{FIRST_RETRY, FactSource, Ports, Scheduler};
use async_trait::async_trait;
use futures_util::FutureExt;
use futures_util::future::{BoxFuture, Shared};
use papote_core::automation::schedule::LocalZone;
use papote_core::automation::{AutomationAgents, RunFacts};
use papote_core::engine::Engine;
use papote_core::general::GeneralSource;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::granted_roots::is_network_path;
use papote_core::plugin::host::HostCapability;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::view::PluginState;
use papote_core::time::{Clock, Timestamp};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

/// The system's time zone, read at each call (jiff looks at the system's setting again
/// after a while, so a zone changed while Papote runs is seen). UTC when it has none.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SystemZone;

impl LocalZone for SystemZone {
    fn offset_seconds(&self, at: Timestamp) -> i32 {
        let Ok(instant) = jiff::Timestamp::from_millisecond(at.0) else {
            return 0;
        };
        jiff::tz::TimeZone::system().to_offset(instant).seconds()
    }
}

/// The facts as the engine has them now. Held weakly: the engine's plugin host holds the
/// automations, which hold the scheduler.
pub(crate) struct EngineFacts {
    engine: Weak<Engine>,
    agents: Arc<EngineAgents>,
    folders: FolderProbes,
    /// The reads of a workspace's agents going on.
    agent_reads: Arc<Mutex<HashMap<WorkspaceSlug, AgentsRead>>>,
}

/// How long the facts wait for a workspace's agents (their files, read from its folder):
/// past it they count as not read, which holds no run back, rather than hold the scheduler
/// (and the book it may hold) on a drive that hangs.
const AGENTS_WAIT: Duration = Duration::from_secs(5);

/// One read of a workspace's agents, shared by every caller waiting on it.
type AgentsRead = Shared<BoxFuture<'static, Option<BTreeSet<String>>>>;

impl EngineFacts {
    /// The agents of `ws`, at most one read of them at a time: a read that hangs is waited on
    /// by the next callers, never started again, until it ends. `None` past [`AGENTS_WAIT`].
    async fn agent_names(&self, ws: &WorkspaceSlug) -> Option<BTreeSet<String>> {
        let read = {
            let mut going = self.agent_reads.lock().unwrap_or_else(|p| p.into_inner());
            let (agents, reads) = (self.agents.clone(), Arc::downgrade(&self.agent_reads));
            let slug = ws.clone();
            // Started when first waited on, after it is in the map: its end takes it out.
            let read = async move {
                let names = tokio::spawn(async move {
                    let names = agents.agent_names(&slug).await;
                    if let Some(reads) = reads.upgrade() {
                        reads
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .remove(&slug);
                    }
                    names
                });
                names.await.ok().flatten()
            };
            going
                .entry(ws.clone())
                .or_insert_with(|| read.boxed().shared())
                .clone()
        };
        tokio::time::timeout(AGENTS_WAIT, read)
            .await
            .unwrap_or(None)
    }
}

/// How long the facts wait for a folder's check: past it the folder counts as unavailable
/// (a drive that hangs holds no run back for longer).
const FOLDER_WAIT: Duration = Duration::from_secs(5);

/// One check of a folder, shared by every caller waiting on it.
type Probe = Shared<BoxFuture<'static, bool>>;

/// Whether folders are there, at most one blocking check per folder at a time: a check that
/// hangs (a drive gone to sleep) is waited on by the next callers, never started again, until
/// it ends. Each caller waits [`FOLDER_WAIT`] at most.
pub(crate) struct FolderProbes {
    going: Arc<Mutex<HashMap<String, Probe>>>,
    wait: Duration,
    /// The blocking check itself.
    look: Arc<dyn Fn(&str) -> bool + Send + Sync>,
}

impl Default for FolderProbes {
    fn default() -> Self {
        Self::new(FOLDER_WAIT, |folder| {
            std::fs::metadata(folder).is_ok_and(|m| m.is_dir())
        })
    }
}

impl FolderProbes {
    /// Probes checking with `look`, each caller waiting `wait` at most.
    pub(crate) fn new(wait: Duration, look: impl Fn(&str) -> bool + Send + Sync + 'static) -> Self {
        Self {
            going: Arc::default(),
            wait,
            look: Arc::new(look),
        }
    }

    /// Whether `folder` is a folder that is there; `false` when its check takes longer than
    /// the wait. A network path is never touched (Windows would send credentials to its
    /// host) and counts as gone.
    pub(crate) async fn is_there(&self, folder: String) -> bool {
        if is_network_path(&folder) {
            return false;
        }
        let probe = {
            let mut going = self.going.lock().unwrap_or_else(|p| p.into_inner());
            going
                .entry(folder.clone())
                .or_insert_with(|| self.start(folder))
                .clone()
        };
        tokio::time::timeout(self.wait, probe)
            .await
            .unwrap_or(false)
    }

    /// Starts the one check of `folder`, which leaves the probes going when it ends,
    /// whoever still waits on it.
    fn start(&self, folder: String) -> Probe {
        let (going, look) = (Arc::downgrade(&self.going), self.look.clone());
        let check = tokio::task::spawn_blocking(move || {
            let there = look(&folder);
            if let Some(going) = going.upgrade() {
                going
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .remove(&folder);
            }
            there
        });
        async move { check.await.unwrap_or(false) }.boxed().shared()
    }
}

#[async_trait]
impl FactSource for EngineFacts {
    async fn facts(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> RunFacts {
        let agents = self.agent_names(ws).await;
        let Some(engine) = self.engine.upgrade() else {
            // The core is stopping: nothing runs.
            return RunFacts {
                folder: false,
                plugin: false,
                capability: false,
                agents,
                providers: BTreeSet::new(),
            };
        };
        let workspaces = engine.workspaces().await.unwrap_or_default();
        let workspace = workspaces.into_iter().find(|w| &w.slug == ws);
        let folder = match workspace.and_then(|w| w.folder) {
            Some(folder) => self.folders.is_there(folder).await,
            None => false,
        };
        let gateway = engine.plugin_gateway();
        let listed = gateway.list(ws).await.ok();
        let view = listed.and_then(|mut all| all.plugins.remove(plugin.as_str()).flatten());
        let added = view.is_some_and(|v| v.added.is_some() && v.state != PluginState::Failed);
        let holds = gateway.holds_host(ws, plugin.as_str(), HostCapability::Automation);
        let options = engine.provider_set().options();
        RunFacts {
            folder,
            plugin: added,
            capability: holds.await.unwrap_or(false),
            agents,
            providers: options.into_iter().map(|p| p.id).collect(),
        }
    }

    async fn holders(&self) -> (Vec<(WorkspaceSlug, PluginId)>, bool) {
        // The core is stopping: there is nothing to wake any more.
        let Some(engine) = self.engine.upgrade() else {
            return (Vec::new(), true);
        };
        let gateway = engine.plugin_gateway();
        let mut holders = Vec::new();
        let Ok(workspaces) = engine.workspaces().await else {
            return (holders, false);
        };
        let mut whole = true;
        for workspace in workspaces {
            let Ok(listed) = gateway.list(&workspace.slug).await else {
                whole = false;
                continue;
            };
            let grants = listed
                .plugins
                .into_values()
                .flatten()
                .filter_map(|v| v.added);
            for grant in grants {
                if grant.permissions.host.contains(&HostCapability::Automation) {
                    holders.push((workspace.slug.clone(), grant.plugin));
                }
            }
        }
        (holders, whole)
    }

    async fn holds(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Result<bool, String> {
        // The core is stopping: there is nothing to wake any more.
        let Some(engine) = self.engine.upgrade() else {
            return Ok(false);
        };
        let workspaces = engine.workspaces().await.map_err(|e| e.to_string())?;
        if !workspaces.iter().any(|w| &w.slug == ws) {
            return Ok(false);
        }
        let gateway = engine.plugin_gateway();
        let holds = gateway.holds_host(ws, plugin.as_str(), HostCapability::Automation);
        holds.await.map_err(|e| e.to_string())
    }
}

impl Wired {
    /// The engine exists: binds it as what knows the workspaces' agents, and makes the
    /// server's scheduler, on the system's time zone, bound to the automations so **Run
    /// now** and every state go through it. The scheduler looks at nothing on its own until
    /// [`Scheduler::spawn`].
    ///
    /// The runs are the engine's unattended turns ([`EngineRuns`]): the scheduler launches
    /// them, and the automations stop and purge them through the same.
    pub(crate) fn bind(
        &self,
        engine: &Arc<Engine>,
        clock: Arc<dyn Clock>,
        general: Arc<dyn GeneralSource>,
    ) -> Arc<Scheduler> {
        self.agents.bind(engine);
        let facts = EngineFacts {
            engine: Arc::downgrade(engine),
            agents: self.agents.clone(),
            folders: FolderProbes::default(),
            agent_reads: Arc::default(),
        };
        let zone = Arc::new(SystemZone);
        let runs = EngineRuns::new(engine, self.store.clone(), clock.clone(), zone.clone());
        let scheduler = Scheduler::new(Ports {
            store: self.store.clone(),
            automations: Arc::downgrade(&self.service),
            launcher: runs.clone(),
            upkeep: runs.clone(),
            clock,
            zone,
            facts: Arc::new(facts),
            general,
            first_retry: FIRST_RETRY,
        });
        self.service.set_run_starter(scheduler.clone());
        self.service.set_run_stopper(runs);
        scheduler
    }
}

impl crate::methods::App {
    /// Starts the automations' scheduler ([`Scheduler::spawn`]): the runs a closed Papote
    /// left open are failed, the plugins that may list automations are woken, and what came
    /// due runs. Call it once, after the server has started and `app.plugins.load()` has
    /// read the workspaces' plugins. The task runs for the process's life.
    pub fn start_automations(&self) -> tokio::task::JoinHandle<()> {
        self.automation_scheduler.spawn()
    }

    /// `plugin` left the added list of `ws` (`plugin.remove`; the store dropped its
    /// automations' rows and marked their runs): its list is forgotten and its runs'
    /// conversations disposed of. What holds a run back moved too.
    pub(crate) async fn automations_after_removal(&self, ws: &WorkspaceSlug, plugin: &str) {
        if let Ok(plugin) = PluginId::parse(plugin) {
            self.automations.plugin_removed(ws, &plugin).await;
        }
        self.automation_scheduler.facts_moved();
    }

    /// After a `plugin.*` method: one that changed a grant (`capability:automation` given or
    /// taken) has the scheduler read the facts again at once, so the panels' "Cannot run"
    /// follows. A grant changed elsewhere (an agent's request, a card) is seen at the timer's
    /// next read of them.
    pub(crate) fn automations_after_plugin_method(
        &self,
        method: &str,
        result: &Result<serde_json::Value, crate::rpc::RpcError>,
    ) {
        const GRANTING: [&str; 5] = [
            "plugin.add",
            "plugin.revoke",
            "plugin.changePermissions",
            "plugin.grantNew",
            "plugin.reload",
        ];
        if result.is_ok() && GRANTING.contains(&method) {
            self.automation_scheduler.facts_moved();
        }
    }
}

#[cfg(test)]
// Test setup panics on a broken fixture: that is a failing test.
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_systems_zone_gives_an_offset_within_a_day() {
        let offset = SystemZone.offset_seconds(Timestamp(1_800_000_000_000));
        assert!((-86_400..=86_400).contains(&offset), "{offset}");
        // An instant no calendar holds is read as UTC rather than refused.
        assert_eq!(SystemZone.offset_seconds(Timestamp(i64::MAX)), 0);
    }

    #[tokio::test]
    async fn a_folder_is_there_only_when_it_is_a_folder_on_this_computer() {
        let probes = FolderProbes::default();
        let tmp = std::env::temp_dir();
        assert!(probes.is_there(tmp.display().to_string()).await);
        let gone = tmp.join("papote-no-such-folder-1c");
        assert!(!probes.is_there(gone.display().to_string()).await);
        assert!(!probes.is_there(r"\\host\share".to_owned()).await);
    }

    #[tokio::test]
    async fn a_check_that_hangs_counts_as_unavailable_and_is_never_started_twice() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let started = Arc::new(AtomicUsize::new(0));
        let (release, hold) = std::sync::mpsc::channel::<()>();
        let hold = Mutex::new(hold);
        let counted = started.clone();
        let probes = FolderProbes::new(Duration::from_millis(20), move |_| {
            counted.fetch_add(1, Ordering::SeqCst);
            // Hangs until released, as a drive that went to sleep.
            let _ = hold.lock().unwrap().recv();
            true
        });
        let folder = || "D:\\asleep".to_owned();
        assert!(!probes.is_there(folder()).await, "a timeout is unavailable");
        assert!(!probes.is_there(folder()).await);
        assert_eq!(started.load(Ordering::SeqCst), 1, "one check at a time");

        // It ends: the next call checks again, and is answered.
        release.send(()).unwrap();
        for _ in 0..500 {
            if probes.going.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        release.send(()).unwrap();
        assert!(probes.is_there(folder()).await);
        assert_eq!(started.load(Ordering::SeqCst), 2);
    }
}
