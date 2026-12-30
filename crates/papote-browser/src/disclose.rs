//! The transparency header: a page load that comes from an agent says so, to the site.
//!
//! The header is `Papote-Agent: 1` (no `X-` prefix, RFC 6648; the User-Agent is never changed).
//! It goes on **main-frame document requests only**: a custom header on a sub-resource, a
//! `fetch` or a frame could make the browser send a CORS preflight and break the page. It is
//! added at the `Fetch.requestPaused` of the request, whose `Fetch.continueRequest` then carries
//! the request's own headers (it replaces them all) and ours. A redirect is paused again, so it
//! carries it too.
//!
//! When it goes, by whose page:
//! - **An agent's own headless page** ([`PageAccess::Limited`]): every main-frame navigation,
//!   if the setting `tellSites` is on.
//! - **A tab the person shared with an agent** ([`PageAccess::Lent`]): only the navigations of
//!   an agent's action. Which navigation a click caused cannot be told for sure, so the
//!   navigations that start while an agent's `open`, `click`, `type`, `press` or `navigate`
//!   runs, or within [`GRACE`] after it, are marked ([`AgentWindow`]). One the person makes in
//!   that window is marked too; none outside it. The person's tab has no `Fetch` otherwise:
//!   it is turned on, for documents only, when such an action starts, and off [`GRACE`] after
//!   the last one ends ([`AgentCall`]).
//! - **Never** on the person's own page ([`PageAccess::Unrestricted`]), nor on the Dashboard's
//!   URL check (its rules never tell).

use crate::client::{CALL_TIMEOUT, CdpClient};
use crate::page::lock;
use papote_core::plugin::browser::PageAccess;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The header's name.
pub(crate) const HEADER: &str = "Papote-Agent";
/// The header's value.
pub(crate) const VALUE: &str = "1";
/// How long after an agent's action on a shared tab a navigation still counts as its own: a
/// click waits 500 ms for the navigation it caused, a script may take a little more.
pub(crate) const GRACE: Duration = Duration::from_millis(1500);

#[derive(Debug, Default)]
struct State {
    /// The agent's actions under way on the page.
    running: u32,
    /// Until when the last one's navigations still count.
    until: Option<Instant>,
    /// Changes whenever an action starts or ends.
    generation: u64,
}

/// When the agent's actions are acting on a shared tab, for [`telling`]. Cheap to clone; clones
/// share it.
#[derive(Debug, Clone)]
pub(crate) struct AgentWindow {
    state: Arc<Mutex<State>>,
    grace: Duration,
}

impl Default for AgentWindow {
    fn default() -> Self {
        Self::with_grace(GRACE)
    }
}

impl AgentWindow {
    /// A window that stays open `grace` after the last action ends.
    pub(crate) fn with_grace(grace: Duration) -> Self {
        Self {
            state: Arc::default(),
            grace,
        }
    }

    /// Whether an action runs, or ended less than the grace ago.
    pub(crate) fn is_open(&self) -> bool {
        let state = lock(&self.state);
        state.running > 0 || state.until.is_some_and(|until| Instant::now() < until)
    }

    fn begin(&self) {
        let mut state = lock(&self.state);
        state.running += 1;
        state.generation += 1;
    }

    /// An action ended: the generation it leaves.
    fn end(&self) -> u64 {
        let mut state = lock(&self.state);
        state.running = state.running.saturating_sub(1);
        state.until = Instant::now().checked_add(self.grace);
        state.generation += 1;
        state.generation
    }

    /// Whether no action runs and none started or ended since the one that left `generation`.
    fn quiet_since(&self, generation: u64) -> bool {
        let state = lock(&self.state);
        state.running == 0 && state.generation == generation
    }

    /// An agent's action starts on the page `session`. Unless the page has a guard of its own
    /// (`guarded`), its `Fetch` is turned on for documents, so their requests can be marked.
    /// The window closes, and that `Fetch` goes, when the returned value is dropped (the grace
    /// later).
    pub(crate) async fn begin_call(
        &self,
        client: &CdpClient,
        session: &str,
        guarded: bool,
    ) -> AgentCall {
        self.begin();
        let mut off = None;
        if !guarded {
            // A page whose `Fetch` cannot be turned on loads as it would: its navigation is
            // not marked, never refused.
            let on = client
                .call(
                    Some(session),
                    "Fetch.enable",
                    documents_only(),
                    CALL_TIMEOUT,
                )
                .await;
            if on.is_ok() {
                off = Some((client.clone(), session.to_owned()));
            }
        }
        AgentCall {
            window: self.clone(),
            off,
        }
    }
}

/// An agent's action on a shared tab, under way: see [`AgentWindow::begin_call`].
#[derive(Debug)]
pub(crate) struct AgentCall {
    window: AgentWindow,
    /// The engine and session whose `Fetch` this call turned on.
    off: Option<(CdpClient, String)>,
}

impl Drop for AgentCall {
    fn drop(&mut self) {
        let ended = self.window.end();
        let Some((client, session)) = self.off.take() else {
            return;
        };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let window = self.window.clone();
        runtime.spawn(async move {
            tokio::time::sleep(window.grace).await;
            // Another action runs or ran since: it turns it off when it ends.
            if window.quiet_since(ended) {
                let _ = client
                    .call(Some(&session), "Fetch.disable", json!({}), CALL_TIMEOUT)
                    .await;
            }
        });
    }
}

/// The `Fetch` filter of a shared tab: documents only, paused before they are sent.
fn documents_only() -> Value {
    json!({ "patterns": [{ "urlPattern": "*", "resourceType": "Document",
                           "requestStage": "Request" }] })
}

/// Whether a main-frame document request of a page with `access`, now, carries the header.
pub(crate) fn telling(access: &PageAccess, window: &AgentWindow) -> bool {
    match access {
        PageAccess::Limited(rules) => rules.tells_sites(),
        PageAccess::Lent { tell_sites, .. } => *tell_sites && window.is_open(),
        PageAccess::Unrestricted => false,
    }
}

/// The headers of the paused request `paused` (a `Fetch.requestPaused`'s params) with the
/// transparency header, whatever it had of that name.
fn headers_with(paused: &Value) -> Value {
    let own = paused
        .pointer("/request/headers")
        .and_then(Value::as_object);
    let mut list: Vec<Value> = own
        .into_iter()
        .flatten()
        .filter(|(name, _)| !name.eq_ignore_ascii_case(HEADER))
        .map(|(name, value)| json!({ "name": name, "value": value.as_str().unwrap_or_default() }))
        .collect();
    list.push(json!({ "name": HEADER, "value": VALUE }));
    Value::Array(list)
}

/// Whether `paused` is a request of the document of the main frame `main_frame`: the only kind
/// the header goes on.
pub(crate) fn is_main_document(paused: &Value, main_frame: &str) -> bool {
    paused["resourceType"] == "Document" && paused["frameId"] == main_frame
}

/// The `Fetch.continueRequest` params that let `paused` go: with the header when `tell` and it
/// is a main-frame document ([`is_main_document`]), else as it is.
pub(crate) fn continue_params(paused: &Value, main_frame: &str, tell: bool) -> Value {
    let mut params = json!({ "requestId": paused["requestId"] });
    if tell && is_main_document(paused, main_frame) {
        params["headers"] = headers_with(paused);
    }
    params
}

/// Lets a request paused on a page without a guard go, with the header when `tell` and it is a
/// main-frame document. In a task: the page's events are not held up.
pub(crate) fn release(
    client: &CdpClient,
    session: &str,
    paused: &Value,
    main_frame: &str,
    tell: bool,
) {
    let params = continue_params(paused, main_frame, tell);
    let (client, session) = (client.clone(), session.to_owned());
    tokio::spawn(async move {
        // A page gone meanwhile has nothing left to let go.
        let _ = client
            .call(
                Some(&session),
                "Fetch.continueRequest",
                params,
                CALL_TIMEOUT,
            )
            .await;
    });
}

#[cfg(test)]
#[path = "disclose_tests.rs"]
mod tests;
