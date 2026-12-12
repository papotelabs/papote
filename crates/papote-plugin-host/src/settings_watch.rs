//! The watcher on the settings files (wiki: Plugin manifest, Stored values, "Hand edits"): the
//! core's own, not `papote:watch`. Every [`WATCH_EVERY`] it looks at the settings file of each
//! plugin whose settings were read (size and modification time, no read) and reads again those
//! that changed, were created or deleted, or whose folder went or came back; a change then
//! reaches the running plugin and the topic ([`crate::settings`]). Polling keeps it the same on
//! every OS without a file-notification dependency; a change shows within about a second.

use crate::host::{Inner, lock};
use crate::settings_file::look;
use std::sync::{Arc, Weak};
use std::time::Duration;

/// How often the settings files are looked at.
pub(crate) const WATCH_EVERY: Duration = Duration::from_secs(1);

/// Starts the watcher of `inner` within the current tokio runtime; it ends with the host. Outside
/// a runtime nothing is watched (the server always builds the host within one).
pub(crate) fn start(inner: Weak<Inner>) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    runtime.spawn(async move {
        let mut tick = tokio::time::interval(WATCH_EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let Some(inner) = inner.upgrade() else {
                return;
            };
            // Stats and small reads: off the async threads.
            if tokio::task::spawn_blocking(move || inner.watch_settings_once())
                .await
                .is_err()
            {
                return;
            }
        }
    });
}

impl Inner {
    /// One look at every settings file read so far, reading again those that changed. An entry
    /// of a plugin no longer added to its workspace (removed, its workspace deleted, an id
    /// gone) is dropped instead: it would otherwise be looked at every second for ever.
    pub(crate) fn watch_settings_once(self: Arc<Self>) {
        let held: Vec<_> = lock(&self.settings)
            .iter()
            .map(|((ws, plugin), c)| (ws.clone(), plugin.clone(), c.seen.clone()))
            .collect();
        let (read, stale): (Vec<_>, Vec<_>) = held
            .into_iter()
            .partition(|(ws, plugin, _)| self.is_added(ws, plugin));
        if !stale.is_empty() {
            let mut cache = lock(&self.settings);
            for (ws, plugin, _) in stale {
                cache.remove(&(ws, plugin));
            }
        }
        for (ws, plugin, seen) in read {
            let folder = lock(&self.folders).get(&ws).cloned();
            if look(folder.as_deref(), &plugin) == seen {
                continue;
            }
            let manifest = self
                .entry(&plugin)
                .and_then(|e| e.manifest.as_ref().ok().cloned());
            if let Some(m) = manifest {
                self.reread_settings(&ws, &m);
            }
        }
    }
}
