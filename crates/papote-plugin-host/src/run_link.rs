//! The core's runs as the server holds them (wiki: Runner plugin, Where the processes live;
//! Runs): one table of runs (`papote-runs`) per workspace and plugin, and the desk where an
//! agent's start or stop waits for the person.
//!
//! **One [`RunTables`] for the server.** The server makes it and hands a [`RunLink`] to the
//! host's [`crate::Sandbox`]; the `run.*` requests of the plugins' runners find their table
//! there. A run therefore outlives its plugin's process: the idle stop, a Reload and a crash
//! leave it running.
//!
//! **Ended** with the plugin's removal from the workspace ([`RunTables::end`], called by the
//! host when the plugin leaves the workspace's list) and with the server
//! ([`RunTables::end_all`], from the host's shutdown).
//!
//! **Stopped under a folder** ([`RunTables::stop_under`]) before a conversation's working
//! folder is ended: whichever plugin started them, the runs inside it would keep it from being
//! removed on Windows.

use papote_core::ids::{IdGen, WorkspaceSlug};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::run::RunDesk;
use papote_core::plugin::working_folder_runs::{FolderRun, FolderRunsStopped};
use papote_core::time::Clock;
use papote_runs::{Runs, StoppedBy};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::per_plugin::{PerPlugin, end_each};
use crate::terminal_titles::{ConversationTitles, NoTitles};

/// The tables of runs of every workspace.
pub struct RunTables {
    ids: Arc<dyn IdGen>,
    clock: Arc<dyn Clock>,
    tables: PerPlugin<Runs>,
}

impl RunTables {
    /// No runs yet; run ids from `ids`, times from `clock`.
    pub fn new(ids: Arc<dyn IdGen>, clock: Arc<dyn Clock>) -> Self {
        Self {
            ids,
            clock,
            tables: PerPlugin::default(),
        }
    }

    /// The runs of `plugin` in `ws`, an empty table on first use. `maxRuns` applies to each
    /// table.
    pub fn runs(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Arc<Runs> {
        self.tables.get_or(ws, plugin, || {
            Runs::new(self.ids.clone(), self.clock.clone())
        })
    }

    /// The runs of `plugin` in `ws`, when it has had a table since it was added. Never makes one.
    pub fn existing(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Option<Arc<Runs>> {
        self.tables.existing(ws, plugin)
    }

    /// Whether `runs` is still the table of `plugin` in `ws`: false once the plugin was
    /// removed, so a start that finished after the removal stops what it started.
    pub fn is_current(&self, ws: &WorkspaceSlug, plugin: &PluginId, runs: &Arc<Runs>) -> bool {
        self.tables.is_current(ws, plugin, runs)
    }

    /// Stops every run of `plugin` in `ws` and forgets them (it was removed from the
    /// workspace).
    pub async fn end(&self, ws: &WorkspaceSlug, plugin: &PluginId) {
        if let Some(runs) = self.tables.take(ws, plugin) {
            runs.stop_all().await;
        }
    }

    /// [`RunTables::end`] on the runtime of the caller, not waited for: the host's list of
    /// added plugins changes in a function that does not wait. Nothing without a runtime, where
    /// no run can have started.
    pub fn end_soon(self: &Arc<Self>, ws: &WorkspaceSlug, plugin: &PluginId) {
        if self.existing(ws, plugin).is_none() {
            return;
        }
        let (me, ws, plugin) = (self.clone(), ws.clone(), plugin.clone());
        crate::per_plugin::end_soon(async move { me.end(&ws, &plugin).await });
    }

    /// Stops every live run of `ws`, in every plugin's table, whose folder is `folder`
    /// (canonical, as [`papote_runs::resolve_cwd`] gives it) or lies inside it, all at once,
    /// each record saying the working folder's end stopped it; waits at most `within`. The
    /// runs stay in their tables, readable, for the plugin to store.
    pub async fn stop_under(
        &self,
        ws: &WorkspaceSlug,
        folder: &Path,
        within: Duration,
    ) -> FolderRunsStopped {
        let mut stops = tokio::task::JoinSet::new();
        for (plugin, runs) in self.tables.of_workspace(ws) {
            let folder = folder.to_owned();
            stops.spawn(async move {
                let infos = runs
                    .stop_under(&folder, StoppedBy::WorktreeEnd, within)
                    .await;
                (plugin, infos)
            });
        }
        let mut done = FolderRunsStopped::default();
        while let Some(joined) = stops.join_next().await {
            let Ok((plugin, infos)) = joined else {
                continue;
            };
            for info in infos {
                let live = info.state.is_live();
                let run = FolderRun {
                    plugin: plugin.clone(),
                    script: info.script,
                    run: info.id,
                };
                if live {
                    done.still_live.push(run);
                } else {
                    done.stopped.push(run);
                }
            }
        }
        let order = |r: &FolderRun| (r.plugin.clone(), r.run.clone());
        done.stopped.sort_by_key(order);
        done.still_live.sort_by_key(order);
        done
    }

    /// Stops every run of every workspace at once (the server stops; its children would die
    /// with it anyway).
    pub async fn end_all(&self) {
        end_each(self.tables.take_all(), |runs| async move {
            runs.stop_all().await
        })
        .await;
    }
}

impl crate::host::Inner {
    /// [`papote_core::plugin::PluginHost::stop_runs_under`]: `folder` resolved in the
    /// workspace's folder as a run's folder is ([`papote_runs::resolve_cwd`], off the async
    /// threads), so both are compared in the same canonical form. A host without runs, a
    /// workspace without a folder, or a folder that is not there (or leads out) holds no run.
    pub(crate) async fn stop_runs_under(
        &self,
        ws: &WorkspaceSlug,
        folder: &str,
        within: Duration,
    ) -> FolderRunsStopped {
        let tables = self.sandbox.as_ref().and_then(|s| s.run.tables.clone());
        let root = crate::host::lock(&self.folders).get(ws).cloned();
        let (Some(tables), Some(root)) = (tables, root) else {
            return FolderRunsStopped::default();
        };
        let rel = folder.to_owned();
        let resolved =
            tokio::task::spawn_blocking(move || papote_runs::resolve_cwd(&root, Some(&rel))).await;
        match resolved {
            Ok(Ok(target)) => tables.stop_under(ws, &target, within).await,
            _ => FolderRunsStopped::default(),
        }
    }
}

/// The runs as the host reaches them for runners (`run.*`), and the desk it shares with the
/// engine ([`papote_core::engine::Engine::run_desk`]). Compared by identity.
#[derive(Clone)]
pub struct RunLink {
    /// The tables; `None`: every `run.*` request is refused (a host in tests; the server binds
    /// its own).
    pub tables: Option<Arc<RunTables>>,
    /// The engine's desk; a desk of its own by default, where no engine opens a ticket: an
    /// agent's start then finds no call and is refused.
    pub desk: Arc<RunDesk>,
    /// Where an agent's run finds its conversation's title for `run.list`; none by default,
    /// the store's on the server ([`RunLink::with_titles`]).
    pub titles: Arc<dyn ConversationTitles>,
}

impl Default for RunLink {
    fn default() -> Self {
        Self {
            tables: None,
            desk: Arc::default(),
            titles: Arc::new(NoTitles),
        }
    }
}

impl RunLink {
    /// `tables`, with a desk of its own until [`RunLink::with_desk`].
    pub fn new(tables: Arc<RunTables>) -> Self {
        Self {
            tables: Some(tables),
            ..Self::default()
        }
    }

    /// Shares `desk`, the engine's, for agents' starts and stops held by the approval mode.
    pub fn with_desk(mut self, desk: Arc<RunDesk>) -> Self {
        self.desk = desk;
        self
    }

    /// Reads the titles of agents' conversations from `titles`, the store's on the server.
    pub fn with_titles(mut self, titles: Arc<dyn ConversationTitles>) -> Self {
        self.titles = titles;
        self
    }
}

impl std::fmt::Debug for RunLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RunLink")
    }
}

impl PartialEq for RunLink {
    fn eq(&self, other: &Self) -> bool {
        let same = match (&self.tables, &other.tables) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same && Arc::ptr_eq(&self.desk, &other.desk) && Arc::ptr_eq(&self.titles, &other.titles)
    }
}

impl Eq for RunLink {}

#[cfg(test)]
#[path = "run_link_tests.rs"]
mod tests;
