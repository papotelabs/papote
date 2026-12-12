//! The person's take-overs of sessions (`terminal.hold`, `terminal.release`; wiki: Terminal
//! plugin, The person's control): the [`TakeOver`] guards, kept by the server's one
//! [`crate::terminal_link::Terminals`] so a hold never outlives what the person holds it from.
//!
//! **Where a guard lives.** The host does not know the person's connection: a view's call
//! reaches it as "the person" ([`crate::callers::Caller::Person`]), with no connection id. So
//! a guard lives with the plugin's **views** in the workspace, one per session, and goes:
//! - on `terminal.release`;
//! - when the session is closed (`terminal.close`), at the next hold or release of the plugin
//!   (a session closed by another path is pruned then);
//! - when the plugin's **last open view** in the workspace closes: the server closes every view
//!   of a connection that ends (`PluginGateway::release_views`), so the hold ends with the
//!   person's last window showing the plugin;
//! - when the plugin leaves the workspace and when the server stops (the registry goes).
//!
//! Two windows holding the same session share one hold: the first `release` ends it.

use papote_core::ids::{TerminalSessionId, WorkspaceSlug};
use papote_core::plugin::names::PluginId;
use papote_terminal::session::{Session, Sessions, TakeOver};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

type Key = (WorkspaceSlug, PluginId);

/// The take-overs alive, by workspace and plugin, then by session.
#[derive(Default)]
pub(crate) struct Holds(Mutex<HashMap<Key, HashMap<TerminalSessionId, TakeOver>>>);

impl Holds {
    fn lock(&self) -> MutexGuard<'_, HashMap<Key, HashMap<TerminalSessionId, TakeOver>>> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Takes `session` of `plugin` in `ws` over for the person, unless it already is; forgets
    /// the holds of sessions `sessions` no longer has.
    pub(crate) fn hold(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        sessions: &Sessions,
        session: &Session,
    ) {
        let pruned: Vec<TakeOver> = {
            let mut all = self.lock();
            let held = all.entry((ws.clone(), plugin.clone())).or_default();
            let gone: Vec<TerminalSessionId> = held
                .keys()
                .filter(|id| sessions.get(id).is_err())
                .cloned()
                .collect();
            let pruned = gone.iter().filter_map(|id| held.remove(id)).collect();
            held.entry(session.id().clone())
                .or_insert_with(|| session.take_over());
            pruned
        };
        // Dropped out of the lock, as in `release`: a take-over's drop takes its session's lock.
        drop(pruned);
    }

    /// Gives `id` back; whether it was held from here.
    pub(crate) fn release(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        id: &TerminalSessionId,
    ) -> bool {
        let gone = self
            .lock()
            .get_mut(&(ws.clone(), plugin.clone()))
            .and_then(|held| held.remove(id));
        // Dropped out of the lock: a take-over's drop takes the session's own lock.
        gone.is_some()
    }

    /// Gives back every session of `plugin` in `ws`: its last view closed, it left the
    /// workspace, or the server stops.
    pub(crate) fn release_all(&self, ws: &WorkspaceSlug, plugin: &PluginId) {
        let gone = self.lock().remove(&(ws.clone(), plugin.clone()));
        drop(gone);
    }

    /// Gives back every session of every workspace.
    pub(crate) fn clear(&self) {
        let gone = std::mem::take(&mut *self.lock());
        drop(gone);
    }
}
