//! The origin rules on an agent's page's own requests (wiki: Browser plugin, decision 3; build
//! piece 4): sub-resources, redirects, the navigations it starts itself, and those of its
//! frames and workers.
//!
//! An agent's page is made with CDP's `Fetch` domain on (`Fetch.enable`, every URL, at the
//! request stage), so the browser pauses each request (`Fetch.requestPaused`) until it is told
//! to go on (`Fetch.continueRequest`) or to fail (`Fetch.failRequest`, `BlockedByClient`). A
//! redirect is paused again as a new request, so it is checked too. A refused request is
//! recorded in the page's log as blocked before it fails, and never sent.
//!
//! A frame of another site and a worker run in a target of their own, whose requests the
//! page's session does not see. The page's session auto-attaches to them
//! (`Target.setAutoAttach`, flattened, each paused until resumed): each gets `Fetch` the same
//! way, and its own children in turn, before it runs (`Runtime.runIfWaitingForDebugger`).
//!
//! The person's page has no guard: it is not limited.

use crate::client::{CALL_TIMEOUT, CdpClient, Event};
use crate::page::lock;
use crate::page_log::PageLog;
use papote_core::plugin::browser::PageAccess;
use serde_json::{Value, json};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use tokio::task::JoinSet;

/// What the page may reach now: set by each call ([`crate::Browser`] passes the host's rules),
/// read by the guard at each request.
pub(crate) type SharedAccess = Arc<Mutex<PageAccess>>;

/// The `Fetch` filter: every request, paused before it is sent.
fn every_request() -> Value {
    json!({ "patterns": [{ "urlPattern": "*", "requestStage": "Request" }] })
}

/// The auto-attach the guard asks for: flattened sessions, each target paused until resumed.
fn auto_attach() -> Value {
    json!({ "autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true })
}

/// The guard of one session (the page's or a child target's): decides its paused requests and
/// guards the targets it attaches.
pub(crate) struct Guard {
    client: CdpClient,
    session: String,
    access: SharedAccess,
    log: Arc<Mutex<PageLog>>,
    /// The children's guards and the decisions under way; aborted with this guard.
    tasks: JoinSet<()>,
}

impl Guard {
    /// The guard of `session`, not yet enabled.
    pub(crate) fn new(
        client: &CdpClient,
        session: &str,
        access: SharedAccess,
        log: Arc<Mutex<PageLog>>,
    ) -> Self {
        Self {
            client: client.clone(),
            session: session.to_owned(),
            access,
            log,
            tasks: JoinSet::new(),
        }
    }

    /// Turns `Fetch` and the auto-attach on for the session. Before anything loads in it.
    pub(crate) async fn enable(&self) -> Result<(), crate::client::CdpError> {
        let session = Some(self.session.as_str());
        self.client
            .call(session, "Fetch.enable", every_request(), CALL_TIMEOUT)
            .await?;
        self.client
            .call(session, "Target.setAutoAttach", auto_attach(), CALL_TIMEOUT)
            .await?;
        Ok(())
    }

    /// Acts on one event of the session: a paused request is decided, an attached target is
    /// guarded. Never waits for the browser: what it sends goes from tasks of the guard.
    pub(crate) fn on_event(&mut self, event: &Event) {
        // Finished decisions and ended children are let go as they come.
        while self.tasks.try_join_next().is_some() {}
        match event.method.as_str() {
            "Fetch.requestPaused" => self.decide(&event.params),
            "Target.attachedToTarget" => {
                let Some(child) = event.params.get("sessionId").and_then(Value::as_str) else {
                    return;
                };
                let worker = event
                    .params
                    .pointer("/targetInfo/type")
                    .and_then(Value::as_str)
                    .is_some_and(|kind| kind.ends_with("worker"));
                let guard = Guard::new(&self.client, child, self.access.clone(), self.log.clone());
                self.tasks.spawn(guard_child(guard, worker));
            }
            _ => {}
        }
    }

    /// Lets a paused request go when the rules allow it; else records it blocked and fails it.
    fn decide(&mut self, params: &Value) {
        let text = |ptr: &str| params.pointer(ptr).and_then(Value::as_str).unwrap_or("");
        let id = text("/requestId").to_owned();
        let url = text("/request/url");
        let verdict = lock(&self.access).check_request(url);
        let (method, params) = match verdict {
            Ok(()) => ("Fetch.continueRequest", json!({ "requestId": id })),
            Err(why) => {
                let network = params.get("networkId").and_then(Value::as_str);
                lock(&self.log).blocked(url, text("/request/method"), &why, network);
                (
                    "Fetch.failRequest",
                    json!({ "requestId": id, "errorReason": "BlockedByClient" }),
                )
            }
        };
        let client = self.client.clone();
        let session = self.session.clone();
        self.tasks.spawn(async move {
            // A page gone meanwhile has nothing left to decide.
            let _ = client
                .call(Some(&session), method, params, CALL_TIMEOUT)
                .await;
        });
    }
}

/// Guards a child target attached paused: its events from now on, `Fetch` and the auto-attach
/// on it, then it runs. A child whose `Fetch` cannot be turned on is left paused, so it never
/// sends a request unguarded (a frame stays blank), save a worker, whose requests the browser
/// may not let a worker's session pause: it runs.
fn guard_child(mut guard: Guard, worker: bool) -> Pin<Box<dyn Future<Output = ()> + Send>> {
    Box::pin(async move {
        let mut events = guard.client.events(&guard.session);
        let enabled = guard.enable().await;
        if enabled.is_ok() || worker {
            let _ = guard
                .client
                .call(
                    Some(&guard.session),
                    "Runtime.runIfWaitingForDebugger",
                    json!({}),
                    CALL_TIMEOUT,
                )
                .await;
        }
        while let Some(event) = events.recv().await {
            guard.on_event(&event);
        }
    })
}
