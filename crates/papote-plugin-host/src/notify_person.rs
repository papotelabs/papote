//! A plugin backend's `notify` notification, `{ title, body?, action?: { label, link } }`
//! ([`papote_core::plugin::plugin_asks`]): a bell entry of kind `notify` the shell shows as it
//! shows a `papote.notify` (a toast, a desktop notification when Papote is not in front), its
//! title signed with the plugin's name, its button a link of the plugin's own workspace.
//!
//! A notification has no answer, so what became of it is in Activity (`interface: "notify"`):
//! shown, refused (a bad title, a link elsewhere, a command, past five a minute) or failed. At
//! most five a minute per plugin and workspace, well-formed or not, reach the core and
//! Activity; the excess is dropped here and logged on the server's stderr (rate-limited) only,
//! so a looping plugin cannot fill Activity.

use crate::host::{Inner, Slot, lock};
use papote_core::notify::RATE_LIMIT;
use papote_core::plugin::plugin_asks::{AskRefusal, PluginNote, notify_activity};
use serde_json::Value;
use std::time::{Duration, Instant};

/// The window of [`RATE_LIMIT`].
const WINDOW: Duration = Duration::from_secs(60);

/// Whether one more `notify` fits at `now` among `times`, the last minute's; counted if so.
fn take(times: &mut Vec<Instant>, now: Instant) -> bool {
    times.retain(|t| now.saturating_duration_since(*t) < WINDOW);
    if times.len() >= RATE_LIMIT {
        return false;
    }
    times.push(now);
    true
}

/// Hands the slot's plugin's `notify` to the core, on a task of its own (a notification is
/// read where nothing may wait), and logs what became of it.
pub(crate) fn notify(host: &Inner, slot: &Slot, params: Value) {
    if !take(&mut lock(&slot.state).notifies, Instant::now()) {
        let rate = AskRefusal::RateLimited("notifications");
        return crate::status::log(slot, format_args!("notify dropped: {rate}"));
    }
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let (ws, plugin) = (slot.ws.clone(), slot.manifest.id.clone());
    let (port, sink) = (host.conversations(), host.sink.clone());
    runtime.spawn(async move {
        let title = params
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let done = match PluginNote::parse(&ws, &params) {
            Ok(note) => port.notify(&ws, &plugin, &note).await,
            Err(e) => Err(e),
        };
        if let Err(e) = &done {
            eprintln!("papote-server: plugin {plugin}: notify not shown: {e}");
        }
        sink.plugin_activity(notify_activity(&ws, &plugin, &title, &done));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_a_minute_well_formed_or_not() {
        let mut times = Vec::new();
        let t0 = Instant::now();
        for i in 0..5 {
            assert!(take(&mut times, t0 + Duration::from_secs(i)));
        }
        assert!(!take(&mut times, t0 + Duration::from_secs(59)));
        assert!(take(&mut times, t0 + WINDOW), "the first left");
    }
}
