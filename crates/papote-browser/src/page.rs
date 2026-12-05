//! One owner's page: a target of the engine attached with a flattened session, and what its
//! events tell (its log, the documents it loaded, when each finished loading).

use crate::client::{CALL_TIMEOUT, CdpClient, CdpError, Event};
use crate::guard::{Guard, SharedAccess};
pub(crate) use crate::page_log::PageLog;
use crate::screencast::Cast;
use papote_core::plugin::browser::{BrowserFailure, PageAccess, Size};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// The most loads remembered, to tell an `open` its document has loaded.
const MAX_LOADS: usize = 16;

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
    pub(crate) size: Size,
    /// What the page may reach, read by its guard at each request.
    access: SharedAccess,
    /// Made for an agent: its requests pass the guard.
    limited: bool,
    _watcher: Watcher,
}

impl Page {
    /// A new blank page of `size` in the engine of `client`, attached and listening.
    ///
    /// An agent's page (`access` limited) is guarded before anything loads in it: each of its
    /// own requests waits for the rules ([`crate::guard`], piece 4). The person's is not.
    ///
    /// Each page is made in a window of its own: a tab behind another is hidden, and a hidden
    /// page renders no frames, so it never answers a wheel event (and would stream nothing,
    /// piece 9). Two owners' pages never hide each other this way.
    ///
    /// `cast` is the owner's stream of frames (piece 9): the page's frames go to it, and it is
    /// told when the page goes. The caller attaches the page to it once made.
    pub(crate) async fn create(
        client: &CdpClient,
        size: Size,
        access: PageAccess,
        cast: Arc<Cast>,
    ) -> Result<Self, BrowserFailure> {
        let call =
            |method: &'static str, params: Value| client.call(None, method, params, CALL_TIMEOUT);
        let created = call(
            "Target.createTarget",
            json!({ "url": "about:blank", "newWindow": true }),
        )
        .await
        .map_err(failed)?;
        let target = string(&created, "targetId")?;
        let attached = call(
            "Target.attachToTarget",
            json!({ "targetId": target, "flatten": true }),
        )
        .await
        .map_err(failed)?;
        let session = string(&attached, "sessionId")?;
        let events = client.events(&session);
        let (loaded, loads) = watch::channel(VecDeque::new());
        let (navigated, navigations) = watch::channel(Navigation::default());
        let log = Arc::new(Mutex::new(PageLog::new()));
        let limited = matches!(access, PageAccess::Limited(_));
        let access: SharedAccess = Arc::new(Mutex::new(access));
        let mut page = Self {
            client: client.clone(),
            main_frame: target.clone(),
            session,
            target,
            log: log.clone(),
            loads,
            navigations,
            size,
            access: access.clone(),
            limited,
            _watcher: Watcher(tokio::spawn(async {})),
        };
        for method in ["Page.enable", "Runtime.enable", "Network.enable"] {
            page.call(method, json!({})).await?;
        }
        page.call("Page.setLifecycleEventsEnabled", json!({ "enabled": true }))
            .await?;
        let tree = page.call("Page.getFrameTree", json!({})).await?;
        if let Some(id) = tree.pointer("/frameTree/frame/id").and_then(Value::as_str) {
            page.main_frame = id.to_owned();
        }
        let guard = if limited {
            let guard = Guard::new(client, &page.session, access, log.clone());
            guard.enable().await.map_err(failed)?;
            Some(guard)
        } else {
            None
        };
        page._watcher = Watcher(tokio::spawn(watch_events(
            events,
            Listeners {
                log,
                loaded,
                navigated,
                main_frame: page.main_frame.clone(),
                guard,
                cast: CastLink {
                    cast,
                    session: page.session.clone(),
                },
            },
        )));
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

    /// Whether the page was made for an agent, its requests guarded.
    pub(crate) fn limited(&self) -> bool {
        self.limited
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
        self.call(
            "Emulation.setDeviceMetricsOverride",
            json!({ "width": size.width, "height": size.height, "deviceScaleFactor": 1, "mobile": false }),
        )
        .await?;
        self.size = size;
        Ok(())
    }

    /// Closes the page in the engine.
    pub(crate) async fn close(self) {
        let params = json!({ "targetId": self.target });
        // A page already gone is closed.
        let _ = self
            .client
            .call(None, "Target.closeTarget", params, CALL_TIMEOUT)
            .await;
    }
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
    log: Arc<Mutex<PageLog>>,
    loaded: watch::Sender<VecDeque<String>>,
    navigated: watch::Sender<Navigation>,
    main_frame: String,
    guard: Option<Guard>,
    cast: CastLink,
}

/// Records each event of the page in `log`, each main-frame load in `loaded` and each
/// main-frame navigation in `navigated`; an agent's page's `guard` decides its requests; a
/// frame goes to the owner's cast.
async fn watch_events(
    mut events: tokio::sync::mpsc::UnboundedReceiver<Event>,
    listeners: Listeners,
) {
    let Listeners {
        log,
        loaded,
        navigated,
        main_frame,
        mut guard,
        cast,
    } = listeners;
    while let Some(event) = events.recv().await {
        if event.method == "Page.screencastFrame" {
            cast.cast.on_frame(&cast.session, event);
            continue;
        }
        if let Some(guard) = guard.as_mut() {
            guard.on_event(&event);
        }
        let now = *navigated.borrow();
        let next = now.after(&event, &main_frame);
        if next != now {
            navigated.send_replace(next);
        }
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
