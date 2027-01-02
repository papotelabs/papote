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
//! Each request is judged three ways: by the rules on its URL's text; by the addresses its name
//! resolves to ([`crate::resolve`]), so a public name of a private address is refused; and, for
//! the machine's own names, by where the page is ([`crate::top`]), so only a local page reaches
//! the machine's services.
//!
//! A frame of another site and a worker run in a target of their own. The page's session
//! auto-attaches to them (`Target.setAutoAttach`, flattened, each paused until resumed), and
//! each auto-attaches its own children in turn before it runs
//! (`Runtime.runIfWaitingForDebugger`). A frame's requests the page's session does not see: it
//! gets `Fetch` the same way. A dedicated worker (`new Worker`, target type `worker`, as a
//! plugin view of Papote's shell runs) has no `Fetch` domain (`Fetch.enable` answers "wasn't
//! found"): the browser pauses its requests, its main script's and those of the workers it
//! starts included, on the session of the frame it belongs to (the page's, or that of the frame
//! of another site that made it), whose guard judges them as any other. So it gets only the
//! auto-attach; `tests/worker_origin.rs` checks on the real engine that its requests are still
//! judged. A child that cannot be guarded so (a frame or another worker whose `Fetch` cannot be
//! turned on, any child whose auto-attach fails) is left paused, and logged.
//!
//! WebRTC is no request: the page's session and each frame's get the script that takes it out
//! of their documents before they run ([`crate::webrtc`]).
//!
//! A WebSocket is no request `Fetch` pauses either, and Chromium resolves a name again after
//! the guard did. Both are held by the engine itself: its Local Network Access refuses a page
//! from a public address any connection to a loopback or private address, `fetch` and
//! WebSocket alike, from every frame (sandboxed `srcdoc` included) and worker, judged by the
//! address it connects to, so a name rebound to the machine is refused too. Measured on Chrome
//! 159 and Edge 159, headless as Papote runs them: refused at once, no prompt
//! (`tests/local_network.rs`, which fails on an engine without it). An older engine was not
//! measured: on one without these checks, a public page's sockets reach the machine. It holds
//! the same for the person's tabs: it is the engine's default, not something Papote sets. It
//! does not cover a page itself on a private or loopback address (a dev server, a host the
//! person listed), which keeps its sockets, nor a top-level load ([`crate::popups`],
//! [`crate::resolve`]).
//!
//! An agent's page bypasses service workers (`Network.setBypassServiceWorker`, its page and
//! its frames): one the person's browsing registered for the site in the shared profile would
//! answer the page's requests, its documents included, where the guard never sees them.
//!
//! The person's page has no guard: it is not limited.

use crate::client::{CALL_TIMEOUT, CdpClient, CdpError, Event};
use crate::disclose::{self, AgentWindow};
use crate::page::lock;
use crate::page_log::PageLog;
use crate::resolve::Resolver;
use crate::top::SharedTop;
use crate::webrtc::WebRtcOff;
use papote_core::plugin::browser::PageAccess;
use serde_json::{Value, json};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use tokio::task::JoinSet;

/// What the page may reach now: set by each call ([`crate::Browser`] passes the host's rules),
/// read by the guard at each request.
pub(crate) type SharedAccess = Arc<Mutex<PageAccess>>;

/// Why a target the guard could not guard is left paused, as its log says.
const UNGUARDED: &str = "a frame or worker whose requests Papote could not guard: it was left \
                         paused, so it never ran";

/// The target type of a dedicated worker, as `Target.attachedToTarget` names it. Its target
/// has no `Fetch` domain; the browser pauses its requests, and those of the workers it starts,
/// on the session of the frame it belongs to, whose guard decides them (checked on the real
/// engine by `tests/worker_origin.rs`). A shared or service worker is not one: it has its own
/// target type and is guarded as a frame is.
const DEDICATED_WORKER: &str = "worker";

/// The target types of a child that loads documents, so gets [`crate::webrtc`]'s script: a
/// frame of another site, and a page shown inside the page (a portal, a prerendered page).
const DOCUMENTS: [&str; 2] = ["iframe", "page"];

/// The `Fetch` filter: every request, paused before it is sent.
fn every_request() -> Value {
    json!({ "patterns": [{ "urlPattern": "*", "requestStage": "Request" }] })
}

/// The auto-attach the guard asks for: flattened sessions, each target paused until resumed.
fn auto_attach() -> Value {
    json!({ "autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true })
}

/// What a page's guards share: the engine, the rules, where the page is, the log and the
/// resolver.
#[derive(Clone)]
pub(crate) struct Ward {
    pub(crate) client: CdpClient,
    pub(crate) access: SharedAccess,
    pub(crate) top: SharedTop,
    pub(crate) log: Arc<Mutex<PageLog>>,
    pub(crate) resolver: Resolver,
    /// When an agent's action runs on the page, for the transparency header ([`crate::disclose`]).
    pub(crate) agent: AgentWindow,
    /// The scripts keeping WebRTC out of the page's documents ([`crate::webrtc`]).
    pub(crate) webrtc: WebRtcOff,
}

/// The guard of one session (the page's or a child target's): decides its paused requests and
/// guards the targets it attaches.
pub(crate) struct Guard {
    ward: Ward,
    session: String,
    /// The page's main frame, for the page's own session: its document requests are
    /// navigations, and its commits move the page ([`crate::top`]). `None` for a child.
    main_frame: Option<String>,
    /// The children's guards and the decisions under way; aborted with this guard.
    tasks: JoinSet<()>,
}

impl Guard {
    /// The guard of the page's own `session`, whose main frame is `main_frame`; not yet
    /// enabled.
    pub(crate) fn new(ward: Ward, session: &str, main_frame: &str) -> Self {
        Self {
            ward,
            session: session.to_owned(),
            main_frame: Some(main_frame.to_owned()),
            tasks: JoinSet::new(),
        }
    }

    fn child(ward: Ward, session: &str) -> Self {
        Self {
            ward,
            session: session.to_owned(),
            main_frame: None,
            tasks: JoinSet::new(),
        }
    }

    /// Turns `Fetch` and the auto-attach on for the session, and for the page's own session
    /// takes WebRTC out of its documents ([`crate::webrtc`]). Before anything loads in it.
    pub(crate) async fn enable(&self) -> Result<(), CdpError> {
        self.call("Fetch.enable", every_request()).await?;
        self.call("Target.setAutoAttach", auto_attach()).await?;
        if self.main_frame.is_some() {
            self.bypass_service_workers().await?;
            self.close_webrtc().await?;
        }
        Ok(())
    }

    /// The session's requests go to the network, never to a service worker: one the person's
    /// own browsing registered for the site (the profile is shared) would answer them itself,
    /// documents included, where the guard never sees them. Only this page's requests: the
    /// worker goes on serving the person's tabs.
    async fn bypass_service_workers(&self) -> Result<(), CdpError> {
        self.call("Network.enable", json!({})).await?;
        self.call("Network.setBypassServiceWorker", json!({ "bypass": true }))
            .await
    }

    /// Takes WebRTC out of the documents the session loads from now on.
    async fn close_webrtc(&self) -> Result<(), CdpError> {
        let ward = &self.ward;
        ward.webrtc.close_in(&ward.client, &self.session).await
    }

    /// Turns on what a child target of type `kind` needs before it runs: as [`Guard::enable`],
    /// but only the auto-attach for a dedicated worker, which has no `Fetch` and whose requests
    /// its frame's session pauses ([`DEDICATED_WORKER`]); a child with documents also loses
    /// WebRTC ([`DOCUMENTS`]). An error leaves the child paused.
    async fn enable_child(&self, kind: &str) -> Result<(), CdpError> {
        if kind == DEDICATED_WORKER {
            return self.call("Target.setAutoAttach", auto_attach()).await;
        }
        self.enable().await?;
        if DOCUMENTS.contains(&kind) {
            // Without it the frame's script never runs (checked on Chrome and Edge 159).
            self.call("Page.enable", json!({})).await?;
            self.bypass_service_workers().await?;
            self.close_webrtc().await?;
        }
        Ok(())
    }

    /// Sends `method` on the guard's session; its result is not needed.
    async fn call(&self, method: &str, params: Value) -> Result<(), CdpError> {
        self.ward
            .client
            .call(Some(&self.session), method, params, CALL_TIMEOUT)
            .await
            .map(|_| ())
    }

    /// Acts on one event of the session: a paused request is decided, an attached target is
    /// guarded, a main-frame commit moves the page. Never waits for the browser: what it sends
    /// goes from tasks of the guard.
    pub(crate) fn on_event(&mut self, event: &Event) {
        // Finished decisions and ended children are let go as they come.
        while self.tasks.try_join_next().is_some() {}
        match event.method.as_str() {
            "Fetch.requestPaused" => self.decide(&event.params),
            "Target.attachedToTarget" => {
                let Some(child) = event.params.get("sessionId").and_then(Value::as_str) else {
                    return;
                };
                let info = |key: &str| {
                    event
                        .params
                        .pointer(&format!("/targetInfo/{key}"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                };
                let guard = Guard::child(self.ward.clone(), child);
                self.tasks
                    .spawn(guard_child(guard, info("type"), info("url")));
            }
            "Page.frameNavigated" if self.main_frame.is_some() => {
                let frame = &event.params["frame"];
                if frame.get("parentId").is_none()
                    && let Some(url) = frame.get("url").and_then(Value::as_str)
                {
                    lock(&self.ward.top).committed(url);
                }
            }
            _ => {}
        }
    }

    /// Lets a paused request go when the rules allow it; else records it blocked and fails it.
    /// A name to resolve is resolved in the decision's task, so other requests do not wait.
    fn decide(&mut self, params: &Value) {
        let text = |ptr: &str| {
            params
                .pointer(ptr)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        let id = text("/requestId");
        let url = text("/request/url");
        let method = text("/request/method");
        let network = params
            .get("networkId")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let navigation = self
            .main_frame
            .as_deref()
            .is_some_and(|main| text("/resourceType") == "Document" && text("/frameId") == main);
        // Judged now, in the order the page made them: where the page is changes with events.
        let local = lock(&self.ward.top).check(&url, navigation);
        let access = lock(&self.ward.access).clone();
        // Only a main-frame document load tells the site it is an agent's.
        let tell = navigation && disclose::telling(&access, &self.ward.agent);
        let paused = params.clone();
        let main_frame = self.main_frame.clone().unwrap_or_default();
        let ward = self.ward.clone();
        let session = self.session.clone();
        self.tasks.spawn(async move {
            let verdict = match local {
                Ok(()) => ward.resolver.check_request(&access, &url).await,
                refused => refused,
            };
            let (method, params) = match verdict {
                Ok(()) => (
                    "Fetch.continueRequest",
                    disclose::continue_params(&paused, &main_frame, tell),
                ),
                Err(why) => {
                    lock(&ward.log).blocked(&url, &method, &why, network.as_deref());
                    (
                        "Fetch.failRequest",
                        json!({ "requestId": id, "errorReason": "BlockedByClient" }),
                    )
                }
            };
            // A page gone meanwhile has nothing left to decide.
            let _ = ward
                .client
                .call(Some(&session), method, params, CALL_TIMEOUT)
                .await;
        });
    }
}

/// Guards a child target of type `kind` attached paused: its events from now on, what
/// [`Guard::enable_child`] turns on, then it runs. A child that cannot be guarded so (a frame or
/// a worker whose `Fetch` cannot be turned on, any child whose auto-attach fails) is left
/// paused and logged, so it never sends a request unguarded (a frame stays blank, a worker
/// never starts). The task ends when the child is detached (its events end).
fn guard_child(
    mut guard: Guard,
    kind: String,
    url: String,
) -> Pin<Box<dyn Future<Output = ()> + Send>> {
    Box::pin(async move {
        let client = guard.ward.client.clone();
        let mut events = client.events(&guard.session);
        if guard.enable_child(&kind).await.is_ok() {
            let _ = guard
                .call("Runtime.runIfWaitingForDebugger", json!({}))
                .await;
        } else {
            let url = if url.is_empty() { "about:blank" } else { &url };
            lock(&guard.ward.log).blocked(url, "GET", UNGUARDED, None);
        }
        while let Some(event) = events.recv().await {
            guard.on_event(&event);
        }
        guard.ward.webrtc.forget(&guard.session);
    })
}

#[cfg(test)]
#[path = "guard_tests.rs"]
mod tests;
