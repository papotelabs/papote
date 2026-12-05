//! Windows an agent's page opens by itself (`window.open`, a link with `target="_blank"`):
//! closed as soon as the browser makes them (wiki: Browser plugin, decision 3; build piece 4).
//!
//! Such a window is a page target of its own, which the page's guard ([`crate::guard`]) does not
//! reach: its requests would go unchecked. The browser tells every new target
//! (`Target.setDiscoverTargets`); one whose opener is an agent's page is closed
//! (`Target.closeTarget`) and logged in that page's log as blocked. The person's pages open
//! windows as they like.
//!
//! **Known gap:** the window is closed when the browser reports it, not before it starts, so a
//! request it makes at once may leave before the close.

use crate::client::{CALL_TIMEOUT, CdpClient, Event};
use crate::page::lock;
use crate::page_log::PageLog;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::task::JoinHandle;

/// Why a window an agent's page opened was closed, as its log says.
const CLOSED: &str = "a window the page opened: an agent's page opens no other window, so \
                      Papote closed it";

/// The agents' pages, by target id, with their logs: the openers whose windows are closed.
#[derive(Debug, Clone, Default)]
pub(crate) struct Openers(Arc<Mutex<HashMap<String, Arc<Mutex<PageLog>>>>>);

impl Openers {
    /// Closes the windows the page `target` opens from now on, logging them in `log`.
    pub(crate) fn add(&self, target: &str, log: Arc<Mutex<PageLog>>) {
        lock(&self.0).insert(target.to_owned(), log);
    }

    /// The page `target` is gone.
    pub(crate) fn remove(&self, target: &str) {
        lock(&self.0).remove(target);
    }

    fn log_of(&self, target: &str) -> Option<Arc<Mutex<PageLog>>> {
        lock(&self.0).get(target).cloned()
    }
}

/// Aborts the watch when the client it watches is let go.
#[derive(Debug)]
pub(crate) struct Watch(JoinHandle<()>);

impl Drop for Watch {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Watches the new targets of `client`'s browser and closes the windows of `openers`' pages.
pub(crate) async fn watch(client: &CdpClient, openers: Openers) -> Result<Watch, String> {
    let events = client.browser_events();
    client
        .call(
            None,
            "Target.setDiscoverTargets",
            json!({ "discover": true }),
            CALL_TIMEOUT,
        )
        .await
        .map_err(|e| e.to_string())?;
    Ok(Watch(tokio::spawn(close_windows(
        client.clone(),
        events,
        openers,
    ))))
}

async fn close_windows(
    client: CdpClient,
    mut events: tokio::sync::mpsc::UnboundedReceiver<Event>,
    openers: Openers,
) {
    while let Some(event) = events.recv().await {
        let Some((target, log)) = opened_by_agent(&event, &openers) else {
            continue;
        };
        let url = event
            .params
            .pointer("/targetInfo/url")
            .and_then(Value::as_str)
            .filter(|u| !u.is_empty())
            .unwrap_or("about:blank")
            .to_owned();
        lock(&log).blocked(&url, "GET", CLOSED, None);
        let client = client.clone();
        tokio::spawn(async move {
            // A window already gone is closed.
            let _ = client
                .call(
                    None,
                    "Target.closeTarget",
                    json!({ "targetId": target }),
                    CALL_TIMEOUT,
                )
                .await;
        });
    }
}

/// The new window's target id and its opener's log, when `event` is a page made by an agent's
/// page.
fn opened_by_agent(event: &Event, openers: &Openers) -> Option<(String, Arc<Mutex<PageLog>>)> {
    if event.method != "Target.targetCreated" {
        return None;
    }
    let info = event.params.get("targetInfo")?;
    if info.get("type").and_then(Value::as_str) != Some("page") {
        return None;
    }
    let opener = info.get("openerId").and_then(Value::as_str)?;
    let log = openers.log_of(opener)?;
    let target = info.get("targetId").and_then(Value::as_str)?.to_owned();
    Some((target, log))
}
