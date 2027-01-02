//! Windows an agent's page opens by itself (`window.open`, a link with `target="_blank"`):
//! closed as soon as the browser makes them (wiki: Browser plugin, decision 3; build piece 4).
//!
//! Such a window is a page target of its own, which the page's guard ([`crate::guard`]) does not
//! reach: its requests would go unchecked. The browser tells every new target
//! (`Target.setDiscoverTargets`); one whose opener is an agent's page is closed
//! (`Target.closeTarget`) and logged in that page's log as blocked. The person's pages open
//! windows as they like.
//!
//! A window such a window opens before it is closed (`window.open()` then `.open()` on it, in
//! one script) is closed the same way: each window being closed counts as an opener until the
//! browser says it is gone.
//!
//! **Known gap:** the window is closed when the browser reports it, not before it starts, so a
//! request it makes at once may leave before the close: its first load, which no guard sees.
//! The engine's Local Network Access does not hold a top-level load, so that first load may
//! reach the machine or the person's network (measured on Edge 159: a public page's
//! `window.open` of `127.0.0.1` reached it); what the window does after it loads is held by
//! it ([`crate::guard`]). Accepted for now: it is one GET whose answer the page cannot read
//! (the window is another site's, then closed). What would close it is a proxy for the
//! engine (`launch.rs` takes one), at the cost of the person's tabs, or making agents' pages
//! in a browser context of their own, which would lose the person's sign-ins.

use crate::client::{CALL_TIMEOUT, CdpClient, Event};
use crate::disguise::Disguise;
use crate::page::lock;
use crate::page_log::PageLog;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::task::JoinHandle;

/// Why a window an agent's page opened was closed, as its log says.
const CLOSED: &str = "a window the page opened: an agent's page opens no other window, so \
                      Papote closed it";

/// One opener whose windows are closed: its log, and whether it is itself a window being
/// closed (let go when the browser says it is gone) rather than an agent's page.
#[derive(Debug, Clone)]
struct Opener {
    log: Arc<Mutex<PageLog>>,
    window: bool,
}

/// The agents' pages, and the windows they opened until those are gone, by target id, with
/// the log of the agent's page: the openers whose windows are closed.
#[derive(Debug, Clone, Default)]
pub(crate) struct Openers(Arc<Mutex<HashMap<String, Opener>>>);

impl Openers {
    /// Closes the windows the page `target` opens from now on, logging them in `log`.
    pub(crate) fn add(&self, target: &str, log: Arc<Mutex<PageLog>>) {
        let opener = Opener { log, window: false };
        lock(&self.0).insert(target.to_owned(), opener);
    }

    /// The page `target` is gone.
    pub(crate) fn remove(&self, target: &str) {
        lock(&self.0).remove(target);
    }

    /// Every page is gone: a new engine was started, and the targets of the last one with it.
    pub(crate) fn clear(&self) {
        lock(&self.0).clear();
    }

    /// Closes the windows the window `target`, itself being closed, opens meanwhile.
    fn add_window(&self, target: &str, log: Arc<Mutex<PageLog>>) {
        let opener = Opener { log, window: true };
        lock(&self.0).insert(target.to_owned(), opener);
    }

    /// The window `target` is gone; an agent's page stays until [`Openers::remove`].
    fn forget_window(&self, target: &str) {
        let mut openers = lock(&self.0);
        if openers.get(target).is_some_and(|o| o.window) {
            openers.remove(target);
        }
    }

    fn log_of(&self, target: &str) -> Option<Arc<Mutex<PageLog>>> {
        lock(&self.0).get(target).map(|o| o.log.clone())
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
///
/// A window a page of the person's opens is given `disguise` ([`crate::disguise`]).
pub(crate) async fn watch(
    client: &CdpClient,
    openers: Openers,
    disguise: Option<Arc<Disguise>>,
) -> Result<Watch, String> {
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
        disguise,
    ))))
}

async fn close_windows(
    client: CdpClient,
    mut events: tokio::sync::mpsc::UnboundedReceiver<Event>,
    openers: Openers,
    disguise: Option<Arc<Disguise>>,
) {
    while let Some(event) = events.recv().await {
        let Some((target, log)) = to_close(&event, &openers) else {
            if let Some(disguise) = &disguise
                && let Some(window) = person_window(&event, &openers)
            {
                disguise.follow(&client, window);
            }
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

/// What `event` asks of the watch: the new window to close and its opener's log, when it is
/// a page made by an agent's page or by a window such a page opened. Each window to close
/// becomes an opener itself until the browser says it is gone (`Target.targetDestroyed`):
/// `window.open()` then `.open()` on the new window runs before the first is closed, and the
/// browser names the first as the second's opener.
fn to_close(event: &Event, openers: &Openers) -> Option<(String, Arc<Mutex<PageLog>>)> {
    if event.method == "Target.targetDestroyed" {
        if let Some(target) = event.params.get("targetId").and_then(Value::as_str) {
            openers.forget_window(target);
        }
        return None;
    }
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
    openers.add_window(&target, log.clone());
    Some((target, log))
}

/// The target id of the window `event` tells of when it is a page opened by another page that
/// is not an agent's (nor a window of one): a window of the person's.
fn person_window<'a>(event: &'a Event, openers: &Openers) -> Option<&'a str> {
    if event.method != "Target.targetCreated" {
        return None;
    }
    let info = event.params.get("targetInfo")?;
    if info.get("type").and_then(Value::as_str) != Some("page") {
        return None;
    }
    let opener = info.get("openerId").and_then(Value::as_str)?;
    if openers.log_of(opener).is_some() {
        return None;
    }
    info.get("targetId").and_then(Value::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn created(target: &str, opener: &str) -> Event {
        Event {
            method: "Target.targetCreated".into(),
            params: json!({ "targetInfo": { "targetId": target, "type": "page",
                "openerId": opener, "url": "" } }),
        }
    }

    fn destroyed(target: &str) -> Event {
        Event {
            method: "Target.targetDestroyed".into(),
            params: json!({ "targetId": target }),
        }
    }

    #[test]
    fn a_window_opened_by_a_window_of_an_agents_page_is_closed_too() {
        let openers = Openers::default();
        let log = Arc::new(Mutex::new(PageLog::new()));
        openers.add("AGENT", log.clone());
        let (first, first_log) = to_close(&created("A", "AGENT"), &openers).expect("closed");
        assert_eq!(first, "A");
        assert!(Arc::ptr_eq(&first_log, &log));
        let (second, second_log) = to_close(&created("B", "A"), &openers).expect("closed too");
        assert_eq!(second, "B");
        assert!(
            Arc::ptr_eq(&second_log, &log),
            "logged in the agent's page's log"
        );
        // Gone windows are let go; the person's windows are left alone.
        to_close(&destroyed("A"), &openers);
        to_close(&destroyed("B"), &openers);
        assert!(openers.log_of("A").is_none() && openers.log_of("B").is_none());
        assert!(openers.log_of("AGENT").is_some());
        assert!(to_close(&created("C", "PERSON"), &openers).is_none());
    }

    #[test]
    fn only_a_window_a_page_of_the_persons_opened_is_followed() {
        let openers = Openers::default();
        openers.add("AGENT", Arc::new(Mutex::new(PageLog::new())));
        assert_eq!(person_window(&created("C", "PERSON"), &openers), Some("C"));
        assert_eq!(person_window(&created("D", "AGENT"), &openers), None);
        assert_eq!(person_window(&destroyed("C"), &openers), None);
    }
}
