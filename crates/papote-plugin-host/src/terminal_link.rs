//! The core's terminals as the server holds them (wiki: Terminal plugin, Where the PTY lives;
//! Sessions and tabs): one registry of sessions per workspace and plugin, the shells detected on
//! the machine, and the desk where an agent's creation waits for the person.
//!
//! **One [`Terminals`] for the server.** The server makes it, hands a [`TerminalLink`] to the
//! host's [`crate::Sandbox`] (the `terminal.*` requests of the plugins' runners) and keeps the
//! same `Arc` for the `pty.*` wire of the widgets, which finds a workspace's sessions with
//! [`Terminals::existing`]. A session therefore outlives its plugin's process: the idle stop, a
//! Reload and a crash leave it running.
//!
//! **Ended** with the plugin's removal from the workspace ([`Terminals::end`], called by the
//! host when the plugin leaves the workspace's list) and with the server ([`Terminals::end_all`],
//! from the host's shutdown).

use papote_core::ids::{IdGen, WorkspaceSlug};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::terminal::CreateDesk;
use papote_core::process_owners::ProcessOwners;
use papote_terminal::profiles::{Detected, Platform, RealSystem, System, detect, find_program};
use papote_terminal::session::{Close, Sessions};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::per_plugin::{PerPlugin, end_each};
use crate::terminal_holds::Holds;
use crate::terminal_titles::{ConversationTitles, NoTitles};

/// The shortest time between two detections: a refresh sooner gets the last one.
pub(crate) const REDETECT_AFTER: Duration = Duration::from_secs(10);

/// Where the profiles come from.
enum Source {
    /// Detected on this machine, at the first use and again on a refresh.
    Machine(Arc<dyn System>, Platform),
    /// Given once: a test's, or an embedder's that detects nothing.
    Fixed(Arc<Detected>),
}

/// The terminals of every workspace, and the shells found on the machine.
pub struct Terminals {
    ids: Arc<dyn IdGen>,
    source: Source,
    /// The last detection and when it ended; detection runs once at a time, so two first uses
    /// detect once.
    detected: tokio::sync::Mutex<Option<(Arc<Detected>, Instant)>>,
    registries: PerPlugin<Sessions>,
    /// The person's take-overs (`terminal.hold`).
    holds: Holds,
    /// Where each session's program is registered while it runs.
    owners: Arc<ProcessOwners>,
}

impl Terminals {
    /// The terminals of this machine: profiles detected by `papote-terminal` on first use
    /// (the probes run through `papote-process`), session ids from `ids`.
    pub fn new(ids: Arc<dyn IdGen>) -> Self {
        Self::with_source(
            ids,
            Source::Machine(Arc::new(RealSystem), Platform::current()),
        )
    }

    /// Terminals whose profiles are `detected`, never detected again: for tests, and a
    /// machine whose detection is done elsewhere.
    pub fn with_profiles(ids: Arc<dyn IdGen>, detected: Detected) -> Self {
        Self::with_source(ids, Source::Fixed(Arc::new(detected)))
    }

    fn with_source(ids: Arc<dyn IdGen>, source: Source) -> Self {
        Self {
            ids,
            source,
            detected: tokio::sync::Mutex::default(),
            registries: PerPlugin::default(),
            holds: Holds::default(),
            owners: ProcessOwners::detached(),
        }
    }

    /// The same, each session's program registered in `owners` (the server's) as its
    /// workspace's terminal while it runs.
    pub fn with_owners(mut self, owners: Arc<ProcessOwners>) -> Self {
        self.owners = owners;
        self
    }

    /// The profiles: the last detection, or a new one when there is none yet or `refresh`
    /// asks (**Detect again**). A detection takes at most about 5 s and never fails. A refresh
    /// within [`REDETECT_AFTER`] of the last detection answers that one: any granted caller,
    /// an agent's tool call included, may ask for one, and every `create` waits behind it.
    pub async fn profiles(&self, refresh: bool) -> Arc<Detected> {
        let (system, platform) = match &self.source {
            Source::Fixed(detected) => return detected.clone(),
            Source::Machine(system, platform) => (system.clone(), *platform),
        };
        let mut cached = self.detected.lock().await;
        match &*cached {
            Some((detected, at)) if !refresh || at.elapsed() < REDETECT_AFTER => detected.clone(),
            _ => {
                let detected = Arc::new(detect(system.as_ref(), platform).await);
                *cached = Some((detected.clone(), Instant::now()));
                detected
            }
        }
    }

    /// The absolute path of a custom profile's `program`: itself when absolute, else found on
    /// the server's `PATH` as the detected shells are ([`find_program`]). Terminals whose
    /// profiles are fixed look on this machine, so a test's custom profile starts a real
    /// program.
    pub async fn find_program(&self, program: &str) -> Option<PathBuf> {
        match &self.source {
            Source::Machine(system, platform) => {
                find_program(system.as_ref(), program, *platform).await
            }
            Source::Fixed(_) => find_program(&RealSystem, program, Platform::current()).await,
        }
    }

    /// The sessions of `plugin` in `ws`, made empty on first use. The limit `maxSessions`
    /// applies to each registry.
    pub fn sessions(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Arc<Sessions> {
        self.registries.get_or(ws, plugin, || {
            Sessions::new(self.ids.clone()).with_owners(self.owners.clone(), ws.clone())
        })
    }

    /// The sessions of `plugin` in `ws`, when it has had any since it was added: what the
    /// `pty.*` wire attaches a widget to. Never makes a registry.
    pub fn existing(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Option<Arc<Sessions>> {
        self.registries.existing(ws, plugin)
    }

    /// Whether `sessions` is still the registry of `plugin` in `ws`: false once the plugin was
    /// removed, so a creation that finished after the removal ends what it started.
    pub fn is_current(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        sessions: &Arc<Sessions>,
    ) -> bool {
        self.registries.is_current(ws, plugin, sessions)
    }

    /// Ends every session of `plugin` in `ws` (it was removed from the workspace): each
    /// terminal is hung up and its tree killed after the grace, all at once.
    pub async fn end(&self, ws: &WorkspaceSlug, plugin: &PluginId) {
        self.holds.release_all(ws, plugin);
        if let Some(sessions) = self.registries.take(ws, plugin) {
            sessions.close_all(Close::HangUp).await;
        }
    }

    /// [`Terminals::end`] on the runtime of the caller, not waited for: the host's list of
    /// added plugins changes in a function that does not wait. Nothing without a runtime,
    /// where no session can have started.
    pub fn end_soon(self: &Arc<Self>, ws: &WorkspaceSlug, plugin: &PluginId) {
        if self.existing(ws, plugin).is_none() {
            return;
        }
        let (me, ws, plugin) = (self.clone(), ws.clone(), plugin.clone());
        crate::per_plugin::end_soon(async move { me.end(&ws, &plugin).await });
    }

    /// Ends every session of every workspace at once, killing each tree (the server stops;
    /// its children would die with it anyway).
    pub async fn end_all(&self) {
        self.holds.clear();
        let all = self.registries.take_all();
        end_each(all, |sessions| async move {
            sessions.close_all(Close::Kill).await
        })
        .await;
    }
}

/// The person's take-overs: see [`crate::terminal_holds`] for where they live and when they go.
impl Terminals {
    pub(crate) fn holds(&self) -> &Holds {
        &self.holds
    }

    /// Gives back every session of `plugin` in `ws` the person took over: its last view closed.
    pub(crate) fn release_holds(&self, ws: &WorkspaceSlug, plugin: &PluginId) {
        self.holds.release_all(ws, plugin);
    }
}

/// The terminals as the host reaches them for runners (`terminal.*`), and the desk it shares
/// with the engine ([`papote_core::engine::Engine::terminal_desk`]). Compared by identity.
#[derive(Clone)]
pub struct TerminalLink {
    /// The terminals; `None`: every `terminal.*` request is refused (a host in tests; the
    /// server binds its own).
    pub terminals: Option<Arc<Terminals>>,
    /// The engine's desk; a desk of its own by default, where no engine opens a ticket: an
    /// agent's creation then finds no call and is refused.
    pub creates: Arc<CreateDesk>,
    /// Where an agent's session finds its conversation's title for `list_sessions`; none by
    /// default (a host in tests), the store's on the server ([`TerminalLink::with_titles`]).
    pub titles: Arc<dyn ConversationTitles>,
}

impl Default for TerminalLink {
    fn default() -> Self {
        Self {
            terminals: None,
            creates: Arc::default(),
            titles: Arc::new(NoTitles),
        }
    }
}

impl TerminalLink {
    /// `terminals`, with a desk of its own until [`TerminalLink::with_creates`].
    pub fn new(terminals: Arc<Terminals>) -> Self {
        Self {
            terminals: Some(terminals),
            ..Self::default()
        }
    }

    /// Shares `desk`, the engine's, for agents' creations held by the approval mode.
    pub fn with_creates(mut self, desk: Arc<CreateDesk>) -> Self {
        self.creates = desk;
        self
    }

    /// Reads the titles of agents' conversations from `titles`, the store's on the server.
    pub fn with_titles(mut self, titles: Arc<dyn ConversationTitles>) -> Self {
        self.titles = titles;
        self
    }
}

impl std::fmt::Debug for TerminalLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TerminalLink")
    }
}

impl PartialEq for TerminalLink {
    fn eq(&self, other: &Self) -> bool {
        let same = match (&self.terminals, &other.terminals) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same && Arc::ptr_eq(&self.creates, &other.creates)
            && Arc::ptr_eq(&self.titles, &other.titles)
    }
}

impl Eq for TerminalLink {}

#[cfg(test)]
#[path = "terminal_link_tests.rs"]
mod tests;
