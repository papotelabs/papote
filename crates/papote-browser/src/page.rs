//! One owner's page: a target of the engine attached with a flattened session, and what its
//! events tell (its log, the documents it loaded, when each finished loading).

use crate::client::{CALL_TIMEOUT, CdpClient, CdpError, Event};
use crate::dialog::{self, Acting};
use crate::disclose::{self, AgentCall, AgentWindow};
use crate::guard::{Guard, SharedAccess, Ward};
use crate::load_error::LoadError;
pub(crate) use crate::page_log::PageLog;
use crate::resolve::Resolver;
use crate::screencast::Cast;
use crate::top::SharedTop;
use crate::typing::PersonTyping;
use crate::webrtc::WebRtcOff;
use crate::world::{self, Worlds};
use papote_core::plugin::browser::{BrowserFailure, PageAccess, Size};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// The most loads remembered, to tell an `open` its document has loaded.
const MAX_LOADS: usize = 16;

/// The command that sets a page's viewport.
const SET_METRICS: &str = "Emulation.setDeviceMetricsOverride";

/// [`SET_METRICS`]'s params for `size`, in CSS pixels at scale 1.
fn metrics_of(size: Size) -> Value {
    json!({ "width": size.width, "height": size.height, "deviceScaleFactor": 1, "mobile": false })
}

/// The main frame's navigations, as its events tell: how many started (a new document, or a
/// move within the document), and whether a document is loading. `click` reads it to tell
/// whether it navigated.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Navigation {
    pub(crate) count: u64,
    pub(crate) loading: bool,
}

impl Navigation {
    /// The state after `event`, for the main frame `main_frame`.
    fn after(mut self, event: &Event, main_frame: &str) -> Self {
        let frame = event.params.get("frameId").and_then(Value::as_str);
        if frame != Some(main_frame) {
            return self;
        }
        match event.method.as_str() {
            "Page.frameStartedLoading" => {
                self.count += 1;
                self.loading = true;
            }
            "Page.frameStoppedLoading" => self.loading = false,
            "Page.navigatedWithinDocument" => self.count += 1,
            _ => {}
        }
        self
    }
}

/// Aborts the event task when the page goes.
#[derive(Debug)]
struct Watcher(JoinHandle<()>);

impl Drop for Watcher {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// One owner's page in the engine.
#[derive(Debug)]
pub(crate) struct Page {
    pub(crate) client: CdpClient,
    session: String,
    target: String,
    pub(crate) main_frame: String,
    pub(crate) log: Arc<Mutex<PageLog>>,
    /// The loader ids of the last main-frame loads, newest last.
    pub(crate) loads: watch::Receiver<VecDeque<String>>,
    /// The main frame's navigations.
    pub(crate) navigations: watch::Receiver<Navigation>,
    /// Whether the main frame shows the engine's error page ([`crate::load_error`]).
    pub(crate) load_error: Arc<Mutex<LoadError>>,
    pub(crate) size: Size,
    /// What the page may reach, read by its guard at each request.
    access: SharedAccess,
    /// Where the page is, for its guard's judging of local requests ([`crate::top`]).
    pub(crate) top: SharedTop,
    /// The core's isolated worlds of the main frame's document ([`crate::world`]).
    pub(crate) worlds: Arc<watch::Sender<Worlds>>,
    /// Whether the owner's input call runs now, for the dialogs it causes ([`crate::dialog`]).
    pub(crate) acting: Acting,
    /// When an agent's action runs on the page, for the transparency header ([`crate::disclose`]).
    agent: AgentWindow,
    /// Made for an agent: its requests pass the guard.
    limited: bool,
    /// The page was an agent's and became a tab of the person's: nothing limits it now.
    lifted: AtomicBool,
    /// WebRTC kept out of an agent's page's documents until it is lifted ([`crate::webrtc`]).
    webrtc: WebRtcOff,
    /// When the person last typed in this page, so an agent's action on that field gives way.
    pub(crate) typing: PersonTyping,
    _watcher: Watcher,
}

impl Page {
    /// A new blank page of `size` in the engine of `client`, attached and listening.
    ///
    /// An agent's page (`access` limited) is guarded before anything loads in it: each of its
    /// own requests waits for the rules ([`crate::guard`], piece 4), names resolved by
    /// `resolver`. The person's is not.
    ///
    /// Each page is made in a window of its own: a tab behind another is hidden, and a hidden
    /// page renders no frames, so it never answers a wheel event (and would stream nothing,
    /// piece 9). Two owners' pages never hide each other this way.
    ///
    /// `cast` is the owner's stream of frames (piece 9): the page's frames go to it, and it is
    /// told when the page goes. The caller attaches the page to it once made.
    ///
    /// A page that fails to be made after its window was is closed: no window is left in the
    /// engine, `Fetch` on and nobody answering it.
    pub(crate) async fn create(
        client: &CdpClient,
        size: Size,
        access: PageAccess,
        cast: Arc<Cast>,
        resolver: Resolver,
    ) -> Result<Self, BrowserFailure> {
        let created = client
            .call(
                None,
                "Target.createTarget",
                json!({ "url": "about:blank", "newWindow": true }),
                CALL_TIMEOUT,
            )
            .await
            .map_err(failed)?;
        let target = string(&created, "targetId")?;
        let made = Self::attach(client, target.clone(), size, access, cast, resolver).await;
        if made.is_err() {
            close_target(client, &target).await;
        }
        made
    }

    /// Attaches the window `target`, made for the page, and sets the page up in it.
    async fn attach(
        client: &CdpClient,
        target: String,
        size: Size,
        access: PageAccess,
        cast: Arc<Cast>,
        resolver: Resolver,
    ) -> Result<Self, BrowserFailure> {
        let attached = client
            .call(
                None,
                "Target.attachToTarget",
                json!({ "targetId": target, "flatten": true }),
                CALL_TIMEOUT,
            )
            .await
            .map_err(failed)?;
        let session = string(&attached, "sessionId")?;
        let events = client.events(&session);
        let on_page = session.as_str();
        let call = |method: &'static str, params: Value| async move {
            client
                .call(Some(on_page), method, params, CALL_TIMEOUT)
                .await
                .map_err(failed)
        };
        // Before anything loads: the page reads as a headed browser's (`crate::disguise`).
        if let Some(disguise) = client.disguise() {
            disguise.apply(client, on_page).await.map_err(failed)?;
        }
        for method in ["Page.enable", "Runtime.enable", "Network.enable"] {
            call(method, json!({})).await?;
        }
        call("Page.setLifecycleEventsEnabled", json!({ "enabled": true })).await?;
        let tree = call("Page.getFrameTree", json!({})).await?;
        let main_frame = tree
            .pointer("/frameTree/frame/id")
            .and_then(Value::as_str)
            .unwrap_or(&target)
            .to_owned();
        let limited = matches!(access, PageAccess::Limited(_));
        let ward = Ward {
            client: client.clone(),
            access: Arc::new(Mutex::new(access)),
            top: SharedTop::default(),
            log: Arc::new(Mutex::new(PageLog::new())),
            resolver,
            agent: AgentWindow::default(),
            webrtc: WebRtcOff::default(),
        };
        let guard = if limited {
            let guard = Guard::new(ward.clone(), &session, &main_frame);
            guard.enable().await.map_err(failed)?;
            Some(guard)
        } else {
            None
        };
        let typing = cast.typing();
        let (loaded, loads) = watch::channel(VecDeque::new());
        let (navigated, navigations) = watch::channel(Navigation::default());
        let worlds = Arc::new(watch::Sender::new(Worlds::new()));
        let acting = Acting::default();
        let load_error = Arc::new(Mutex::new(LoadError::default()));
        let watcher = Watcher(tokio::spawn(watch_events(
            events,
            Listeners {
                client: client.clone(),
                session: session.clone(),
                log: ward.log.clone(),
                loaded,
                navigated,
                load_error: load_error.clone(),
                worlds: worlds.clone(),
                acting: acting.clone(),
                main_frame: main_frame.clone(),
                guard,
                disclosure: Disclosure {
                    access: ward.access.clone(),
                    window: ward.agent.clone(),
                },
                cast: CastLink {
                    cast,
                    session: session.clone(),
                },
            },
        )));
        let mut page = Self {
            client: client.clone(),
            main_frame,
            session,
            target,
            log: ward.log,
            loads,
            navigations,
            load_error,
            size,
            access: ward.access,
            top: ward.top,
            worlds,
            acting,
            agent: ward.agent,
            limited,
            lifted: AtomicBool::new(false),
            webrtc: ward.webrtc,
            typing,
            _watcher: watcher,
        };
        page.resize(size).await?;
        Ok(page)
    }

    /// Sends `method` to this page.
    pub(crate) async fn call(&self, method: &str, params: Value) -> Result<Value, BrowserFailure> {
        self.client
            .call(Some(&self.session), method, params, CALL_TIMEOUT)
            .await
            .map_err(failed)
    }

    /// Sets what the page may reach from now on: the rules as the host read them for this call.
    pub(crate) fn set_access(&self, access: PageAccess) {
        *lock(&self.access) = access;
    }

    /// The site the tab is lent to an agent for in this call ([`PageAccess::shared_site`]):
    /// what it logged is answered for that site alone.
    pub(crate) fn shared_site(&self) -> Option<String> {
        lock(&self.access).shared_site().map(str::to_owned)
    }

    /// An agent's action starts on this page, with `access` (what the host said for the call).
    /// On a tab lent to an agent, with the setting on, the navigations it causes will carry the
    /// transparency header until the returned value is dropped, and a little after
    /// ([`crate::disclose`]). Nothing for any other access.
    pub(crate) async fn agent_acts(&self, access: &PageAccess) -> Option<AgentCall> {
        if !matches!(
            access,
            PageAccess::Lent {
                tell_sites: true,
                ..
            }
        ) {
            return None;
        }
        let call = self
            .agent
            .begin_call(&self.client, &self.session, self.limited);
        Some(call.await)
    }

    /// Whether the page is an agent's, its requests guarded.
    pub(crate) fn limited(&self) -> bool {
        self.limited && !self.lifted.load(Ordering::SeqCst)
    }

    /// The page is the person's now (its conversation ended): its guard lets everything pass
    /// from this request on, and it counts as a page made for the person. Its later documents
    /// have WebRTC once the future answered ends ([`WebRtcOff::lift`]: bounded, never failing),
    /// which its caller awaits before handing the page over; it borrows nothing of the page.
    pub(crate) fn lift_limits(&self) -> impl Future<Output = ()> + Send + 'static {
        self.set_access(PageAccess::Unrestricted);
        self.lifted.store(true, Ordering::SeqCst);
        self.webrtc.lift(&self.client)
    }

    /// The page's target id.
    pub(crate) fn target(&self) -> &str {
        &self.target
    }

    /// The page's flattened session.
    pub(crate) fn session(&self) -> &str {
        &self.session
    }

    /// Whether the page is still there: its engine runs and its session is attached.
    pub(crate) fn is_alive(&self) -> bool {
        self.client.attached(&self.session)
    }

    /// Sets the page's size (its viewport, in CSS pixels at scale 1). No reload.
    pub(crate) async fn resize(&mut self, size: Size) -> Result<(), BrowserFailure> {
        self.call(SET_METRICS, metrics_of(size)).await?;
        self.size = size;
        Ok(())
    }

    /// [`Page::resize`] for a viewer's box, waiting no longer than `wait`. While a navigation
    /// to another site is pending the browser answers only once it commits or fails (20 s and
    /// more for an address that never answers), and the caller holds the tab meanwhile: past
    /// `wait` the size is taken as set, since the browser applies it then. Other failures
    /// leave the size as it was.
    pub(crate) async fn follow_size(&mut self, size: Size, wait: Duration) {
        let session = Some(self.session.as_str());
        let set = self
            .client
            .call(session, SET_METRICS, metrics_of(size), wait);
        if let Ok(_) | Err(CdpError::Timeout { .. }) = set.await {
            self.size = size;
        }
    }

    /// Closes the page in the engine.
    pub(crate) async fn close(self) {
        close_target(&self.client, &self.target).await;
    }
}

/// Closes the window `target`. One already gone is closed.
async fn close_target(client: &CdpClient, target: &str) {
    let params = json!({ "targetId": target });
    let _ = client
        .call(None, "Target.closeTarget", params, CALL_TIMEOUT)
        .await;
}

/// The page's link to its owner's cast: frames go to it, and the page's end (its events done,
/// or the page dropped, which aborts the task) detaches it.
struct CastLink {
    cast: Arc<Cast>,
    session: String,
}

impl Drop for CastLink {
    fn drop(&mut self) {
        self.cast.detached(&self.session);
    }
}

/// What a page's events update.
struct Listeners {
    client: CdpClient,
    session: String,
    log: Arc<Mutex<PageLog>>,
    loaded: watch::Sender<VecDeque<String>>,
    navigated: watch::Sender<Navigation>,
    load_error: Arc<Mutex<LoadError>>,
    worlds: Arc<watch::Sender<Worlds>>,
    acting: Acting,
    main_frame: String,
    guard: Option<Guard>,
    disclosure: Disclosure,
    cast: CastLink,
}

/// What a page without a guard needs to let its paused document requests go
/// ([`crate::disclose`]): they are paused only while an agent acts on the shared tab.
struct Disclosure {
    access: SharedAccess,
    window: AgentWindow,
}

/// Records each event of the page in `log`, each main-frame load in `loaded`, each main-frame
/// navigation in `navigated` and the core's worlds in `worlds`; answers its dialogs; an
/// agent's page's `guard` decides its requests; a frame goes to the owner's cast.
async fn watch_events(
    mut events: tokio::sync::mpsc::UnboundedReceiver<Event>,
    listeners: Listeners,
) {
    let Listeners {
        client,
        session,
        log,
        loaded,
        navigated,
        load_error,
        worlds,
        acting,
        main_frame,
        mut guard,
        disclosure,
        cast,
    } = listeners;
    while let Some(event) = events.recv().await {
        if event.method == "Page.screencastFrame" {
            cast.cast.on_frame(&cast.session, event);
            continue;
        }
        if event.method == "Page.javascriptDialogOpening" {
            dialog::on_opening(&client, &session, &event.params, &acting, &log);
            continue;
        }
        if let Some(guard) = guard.as_mut() {
            guard.on_event(&event);
        } else if event.method == "Fetch.requestPaused" {
            let access = lock(&disclosure.access).clone();
            let tell = disclose::telling(&access, &disclosure.window);
            disclose::release(&client, &session, &event.params, &main_frame, tell);
            continue;
        }
        world::track(&worlds, &event, &main_frame);
        let now = *navigated.borrow();
        let next = now.after(&event, &main_frame);
        if next != now {
            navigated.send_replace(next);
        }
        lock(&load_error).record(&event, &main_frame);
        let load = lock(&log).record(&event, &main_frame);
        if let Some(loader) = load {
            loaded.send_modify(|loads| {
                if loads.len() == MAX_LOADS {
                    loads.pop_front();
                }
                loads.push_back(loader);
            });
        }
    }
}

/// Locks a plain mutex, taking the value of a poisoned one: the log is whole between
/// statements.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|p| p.into_inner())
}

/// A CDP error as the request's failure.
pub(crate) fn failed(error: CdpError) -> BrowserFailure {
    BrowserFailure::Failed(error.to_string())
}

fn string(value: &Value, key: &str) -> Result<String, BrowserFailure> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| BrowserFailure::Failed(format!("the browser's answer has no {key}")))
}

#[cfg(test)]
#[path = "page_tests.rs"]
mod tests;
