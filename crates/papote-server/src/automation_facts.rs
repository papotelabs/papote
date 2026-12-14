//! What the automations' scheduler reads of this server: why an automation cannot run at all
//! ([`EngineFacts`], from the engine's workspaces, plugins, agents and providers), this
//! computer's time zone ([`SystemZone`]), and how the scheduler is wired to them
//! ([`Wired::bind`]).

use crate::automation_methods::{EngineAgents, Wired};
use crate::automation_run::EngineRuns;
use crate::automation_scheduler::{FactSource, Ports, Scheduler};
use async_trait::async_trait;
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
use std::collections::BTreeSet;
use std::sync::{Arc, Weak};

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
}

/// Whether `folder` is a folder that is there. A network path is never touched (Windows
/// would send credentials to its host) and counts as gone.
async fn is_there(folder: String) -> bool {
    if is_network_path(&folder) {
        return false;
    }
    let there = move || std::fs::metadata(&folder).is_ok_and(|m| m.is_dir());
    tokio::task::spawn_blocking(there).await.unwrap_or(false)
}

#[async_trait]
impl FactSource for EngineFacts {
    async fn facts(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> RunFacts {
        let agents = self.agents.agent_names(ws).await;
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
            Some(folder) => is_there(folder).await,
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

    async fn holders(&self) -> Vec<(WorkspaceSlug, PluginId)> {
        let Some(engine) = self.engine.upgrade() else {
            return Vec::new();
        };
        let gateway = engine.plugin_gateway();
        let mut holders = Vec::new();
        for workspace in engine.workspaces().await.unwrap_or_default() {
            let Ok(listed) = gateway.list(&workspace.slug).await else {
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
        holders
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
        };
        let runs = EngineRuns::new(engine, clock.clone(), Arc::new(SystemZone));
        let scheduler = Scheduler::new(Ports {
            store: self.store.clone(),
            automations: Arc::downgrade(&self.service),
            launcher: runs.clone(),
            clock,
            zone: Arc::new(SystemZone),
            facts: Arc::new(facts),
            general,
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
}

#[cfg(test)]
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
        let tmp = std::env::temp_dir();
        assert!(is_there(tmp.display().to_string()).await);
        let gone = tmp.join("papote-no-such-folder-1c");
        assert!(!is_there(gone.display().to_string()).await);
        assert!(!is_there(r"\\host\share".to_owned()).await);
    }
}
