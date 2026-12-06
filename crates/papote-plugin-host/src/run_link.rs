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

use papote_core::ids::{IdGen, WorkspaceSlug};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::run::RunDesk;
use papote_core::time::Clock;
use papote_runs::Runs;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::terminal_titles::{ConversationTitles, NoTitles};

type Key = (WorkspaceSlug, PluginId);

/// The tables of runs of every workspace.
pub struct RunTables {
    ids: Arc<dyn IdGen>,
    clock: Arc<dyn Clock>,
    tables: Mutex<HashMap<Key, Arc<Runs>>>,
}

impl RunTables {
    /// No runs yet; run ids from `ids`, times from `clock`.
    pub fn new(ids: Arc<dyn IdGen>, clock: Arc<dyn Clock>) -> Self {
        Self {
            ids,
            clock,
            tables: Mutex::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<Key, Arc<Runs>>> {
        self.tables.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The runs of `plugin` in `ws`, an empty table on first use. `maxRuns` applies to each
    /// table.
    pub fn runs(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Arc<Runs> {
        self.lock()
            .entry((ws.clone(), plugin.clone()))
            .or_insert_with(|| Arc::new(Runs::new(self.ids.clone(), self.clock.clone())))
            .clone()
    }

    /// The runs of `plugin` in `ws`, when it has had a table since it was added. Never makes one.
    pub fn existing(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Option<Arc<Runs>> {
        self.lock().get(&(ws.clone(), plugin.clone())).cloned()
    }

    /// Whether `runs` is still the table of `plugin` in `ws`: false once the plugin was
    /// removed, so a start that finished after the removal stops what it started.
    pub fn is_current(&self, ws: &WorkspaceSlug, plugin: &PluginId, runs: &Arc<Runs>) -> bool {
        self.lock()
            .get(&(ws.clone(), plugin.clone()))
            .is_some_and(|held| Arc::ptr_eq(held, runs))
    }

    /// Stops every run of `plugin` in `ws` and forgets them (it was removed from the
    /// workspace).
    pub async fn end(&self, ws: &WorkspaceSlug, plugin: &PluginId) {
        let removed = self.lock().remove(&(ws.clone(), plugin.clone()));
        if let Some(runs) = removed {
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
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            let (me, ws, plugin) = (self.clone(), ws.clone(), plugin.clone());
            runtime.spawn(async move { me.end(&ws, &plugin).await });
        }
    }

    /// Stops every run of every workspace at once (the server stops; its children would die
    /// with it anyway).
    pub async fn end_all(&self) {
        let all: Vec<Arc<Runs>> = self.lock().drain().map(|(_, r)| r).collect();
        let mut ends = tokio::task::JoinSet::new();
        for runs in all {
            ends.spawn(async move { runs.stop_all().await });
        }
        while ends.join_next().await.is_some() {}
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
