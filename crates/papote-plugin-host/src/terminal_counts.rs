//! The Terminal plugin's sessions, counted for its status item (wiki: Terminal plugin, the
//! status item "N terminals running"). A status item cannot ask the core: `terminal.*` needs a
//! caller, and a status refresh or a timer has none. So the core tells the plugin: each start
//! of a plugin granted `permissions.host: ["terminal"]` gets, at once, the counts of its
//! sessions in its workspace ([`TERMINAL_SESSIONS_CHANGED`]), then each change of them, a burst
//! merged into its last value (the registry's `watch`, [`Sessions::watch_counts`]).
//!
//! One task per start, holding neither the process nor the registry: it ends when the process
//! is gone, or when the registry is (the plugin was removed, the server stops). The grant is
//! read again before each notification, as the `terminal.*` requests read it.

use papote_core::plugin::host::HostCapability;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::terminal::{TERMINAL_API, TERMINAL_SESSIONS_CHANGED};
use papote_terminal::session::{SessionCounts, Sessions};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::watch;

use crate::client::Client;
use crate::host::{Inner, Slot};

/// The params of [`TERMINAL_SESSIONS_CHANGED`].
pub(crate) fn params(counts: SessionCounts) -> Value {
    json!({ "v": TERMINAL_API, "running": counts.running, "ended": counts.ended })
}

impl Inner {
    /// Tells `client`, just started for `slot`, the counts of its sessions now and as they
    /// change, when the server holds terminals and the plugin is granted `terminal`. Makes the
    /// plugin's registry when it has none yet, empty.
    pub(crate) fn forward_terminal_counts(&self, slot: &Slot, client: &Arc<Client>) {
        let Some(terminals) = self
            .sandbox
            .as_ref()
            .and_then(|s| s.terminal.terminals.as_ref())
        else {
            return;
        };
        let Ok(plugin) = PluginId::parse(slot.manifest.id.as_str()) else {
            return;
        };
        let granted = crate::requests_browser::holds(
            self.me.clone(),
            slot.ws.clone(),
            plugin.clone(),
            HostCapability::Terminal,
        );
        if !granted() {
            return;
        }
        let sessions: Arc<Sessions> = terminals.sessions(&slot.ws, &plugin);
        let counts = sessions.watch_counts();
        // The receiver alone: holding the registry would keep its watch from ending.
        drop(sessions);
        let to = Arc::downgrade(client);
        let gone = client.gone();
        tokio::spawn(forward(counts, gone, move |counts| {
            let Some(client) = to.upgrade() else {
                return false;
            };
            if granted() {
                client.notify(TERMINAL_SESSIONS_CHANGED, params(counts));
            }
            true
        }));
    }
}

/// Sends the counts now, then each change, until `gone` turns true, the watch ends, or `send`
/// answers `false` (its client was dropped).
pub(crate) async fn forward(
    mut counts: watch::Receiver<SessionCounts>,
    mut gone: watch::Receiver<bool>,
    send: impl Fn(SessionCounts) -> bool,
) {
    loop {
        let now = *counts.borrow_and_update();
        if !send(now) {
            return;
        }
        tokio::select! {
            changed = counts.changed() => if changed.is_err() { return },
            // An error: the supervisor is gone, and the process with it.
            _ = gone.wait_for(|gone| *gone) => return,
        }
    }
}

#[cfg(test)]
#[path = "terminal_counts_tests.rs"]
mod tests;
