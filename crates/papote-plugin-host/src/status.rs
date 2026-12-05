//! `shell.status` items with a `handler`: the core asks their value when the plugin starts or
//! the shell asks for a refresh, and the plugin pushes new ones with the `status.changed`
//! notification, `{ "id": <item>, "value": { text, icon?, tone?, tooltip?, link? } }`.
//! Each value is published at `["plugins", <id>, "status", <index>, "value"]`.
//!
//! The other notifications a plugin sends, `view.event` `{ name, data }` and a link owner's
//! `linksChanged` `{ schemes?, links? }`, are checked ([`PluginEvent::from_plugin`],
//! [`LinksChanged::from_plugin`]) and relayed through the sink; a malformed one is logged and
//! dropped. A `notice` `{ title, body? }` goes to the bell and a toast, at most one every few
//! seconds and the same title once in ten minutes ([`plugin_notice`]).
//!
//! `status.changed`, `view.event` and `linksChanged` reach every watcher of the workspace, so
//! each is limited per plugin and workspace ([`crate::push_rate`]): the excess is dropped and
//! logged once per burst.

use crate::client::Client;
use crate::host::{Inner, Slot, lock, status_params};
use crate::push_rate::{PER_SECOND, Push, Verdict};
use papote_core::not_found::NotFoundReason;
use papote_core::plugin::PluginError;
use papote_core::plugin::activity::{ACTIVITY, Activity};
use papote_core::plugin::event::{PluginEvent, VIEW_EVENT};
use papote_core::plugin::links_changed::{LINKS_CHANGED, LinksChanged};
use papote_core::plugin::manifest::BackendKind;
use papote_core::plugin::plugin_notice::{self, PLUGIN_NOTICE};
use papote_core::plugin::view::{StatusValue, paths};
use papote_core::view::PatchOp;
use serde_json::Value;
use std::sync::Arc;
use std::time::Instant;

/// The notification a plugin sends to push a status value.
pub const STATUS_CHANGED: &str = "status.changed";

fn store(host: &Inner, slot: &Slot, index: usize, value: &StatusValue) {
    {
        let mut st = lock(&slot.state);
        if let Some(v) = st.values.get_mut(index) {
            *v = Some(value.clone());
        }
    }
    host.publish(
        slot,
        vec![PatchOp::set(
            paths::status_value(&slot.manifest.id, index),
            value,
        )],
    );
}

/// Asks the handler of item `index` for its value (starting the plugin if needed), then
/// stores and publishes it.
pub(crate) async fn refresh(
    host: &Arc<Inner>,
    slot: &Arc<Slot>,
    index: usize,
) -> Result<StatusValue, PluginError> {
    let _in_use = crate::lifecycle::InUse::of(slot);
    let client = host.ensure_running(slot).await?;
    refresh_with(host, slot, index, &client).await
}

async fn refresh_with(
    host: &Inner,
    slot: &Slot,
    index: usize,
    client: &Client,
) -> Result<StatusValue, PluginError> {
    let entry = slot.manifest.contribute.status.get(index).ok_or_else(|| {
        PluginError::not_found(NotFoundReason::Undeclared, format!("status item {index}"))
    })?;
    let Some(handler) = &entry.handler else {
        return Err(PluginError::Invalid(format!(
            "status item {:?} is drawn by a view, not a handler",
            entry.id
        )));
    };
    let params = status_params(slot, &entry.id);
    let raw = client.call(handler, params, host.timeouts.handler).await?;
    let value = StatusValue::from_plugin(raw)
        .map_err(|e| PluginError::Protocol(format!("{handler} returned {e}")))?;
    store(host, slot, index, &value);
    Ok(value)
}

/// After a start: every handler item's first value.
pub(crate) async fn refresh_all(host: Arc<Inner>, slot: Arc<Slot>, client: Arc<Client>) {
    for (index, entry) in slot.manifest.contribute.status.iter().enumerate() {
        if entry.handler.is_none() {
            continue;
        }
        if let Err(e) = refresh_with(&host, &slot, index, &client).await {
            eprintln!(
                "papote-server: plugin {} status {:?}: {e}",
                slot.manifest.id, entry.id
            );
        }
    }
}

/// A notification from the plugin: `status.changed`, `view.event`, or a log line.
pub(crate) fn on_notification(host: &Inner, slot: &Slot, method: &str, params: Value) {
    let id = &slot.manifest.id;
    let push = match method {
        STATUS_CHANGED => Some(Push::StatusChanged),
        VIEW_EVENT => Some(Push::ViewEvent),
        LINKS_CHANGED => Some(Push::LinksChanged),
        _ => None,
    };
    if let Some(push) = push {
        let verdict = lock(&slot.state).pushes.take(push, Instant::now());
        match verdict {
            Verdict::Relay => {}
            Verdict::RelayAfter { dropped } => eprintln!(
                "papote-server: plugin {id}: {method}: {dropped} dropped, over {PER_SECOND} a \
                 second; relayed again"
            ),
            Verdict::Drop { first } => {
                if first {
                    eprintln!(
                        "papote-server: plugin {id}: {method}: over {PER_SECOND} a second, \
                         the excess is dropped"
                    );
                }
                return;
            }
        }
    }
    match method {
        STATUS_CHANGED => status_changed(host, slot, &params),
        VIEW_EVENT => match PluginEvent::from_plugin(&slot.ws, id, params) {
            Ok(event) => host.sink.plugin_event(event),
            Err(e) => eprintln!("papote-server: plugin {id}: {VIEW_EVENT} dropped: {e}"),
        },
        LINKS_CHANGED => match LinksChanged::from_plugin(&slot.ws, &slot.manifest, params) {
            Ok(event) => host.sink.links_changed(event),
            Err(e) => eprintln!("papote-server: plugin {id}: {LINKS_CHANGED} dropped: {e}"),
        },
        PLUGIN_NOTICE => notice_raised(host, slot, params),
        // Only a runner reports activity (the component cannot: the runner drops it); a
        // native plugin's would be its own word.
        ACTIVITY if slot.manifest.backend.as_ref().map(|b| b.kind()) == Some(BackendKind::Wasm) => {
            match Activity::from_runner(&slot.ws, id, params) {
                Ok(activity) => {
                    eprintln!("papote-server: {activity}");
                    crate::lifecycle::count_program(slot, &activity);
                    host.sink.plugin_activity(activity);
                }
                Err(e) => eprintln!("papote-server: plugin {id}: {ACTIVITY} dropped: {e}"),
            }
        }
        "notifications/message" => {
            let data = params.get("data").cloned().unwrap_or(Value::Null);
            eprintln!("papote-server: plugin {id} logs: {data}");
        }
        _ => {}
    }
}

/// `status.changed`: the new value of one of the plugin's handler items, kept and told.
fn status_changed(host: &Inner, slot: &Slot, params: &Value) {
    let id = &slot.manifest.id;
    let item = params.get("id").and_then(Value::as_str).unwrap_or_default();
    let index = slot
        .manifest
        .contribute
        .status
        .iter()
        .position(|s| s.id == item && s.handler.is_some());
    let value = params
        .get("value")
        .cloned()
        .ok_or_else(|| "no `value`".to_owned())
        .and_then(StatusValue::from_plugin);
    match (index, value) {
        (Some(i), Ok(v)) => store(host, slot, i, &v),
        (None, _) => {
            eprintln!("papote-server: plugin {id}: {STATUS_CHANGED} for unknown item {item:?}")
        }
        (_, Err(e)) => eprintln!("papote-server: plugin {id}: {STATUS_CHANGED}: {e}"),
    }
}

/// A notice the plugin raises: told unless it comes too soon or was told already.
fn notice_raised(host: &Inner, slot: &Slot, params: Value) {
    let id = &slot.manifest.id;
    let notice = match plugin_notice::from_plugin(&slot.ws, &slot.manifest, params) {
        Ok(notice) => notice,
        Err(e) => return eprintln!("papote-server: plugin {id}: {PLUGIN_NOTICE} dropped: {e}"),
    };
    let allowed = lock(&slot.state)
        .notices
        .allow(&notice.title, std::time::Instant::now());
    if allowed {
        host.sink.notice(notice);
    } else {
        eprintln!("papote-server: plugin {id}: {PLUGIN_NOTICE} dropped: too soon, or told already");
    }
}
