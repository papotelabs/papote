//! The streams of pages' frames to the shell (wiki: Browser plugin, decision 5, piece 9): CDP's
//! `Page.startScreencast` on each watched page, paced by the core's [`Pacer`].
//!
//! One [`Cast`] per owner, made when its first page opens or its first viewer comes. A stream
//! follows its **owner**, not one page: when the owner's page is replaced or closed (the idle
//! stop, a crash) and opened again, the new page is cast to the same viewers. The browser's
//! commands for a cast (start, stop, acknowledge) go through one task per cast, in order, so a
//! stop never overtakes its start.

use crate::client::{CALL_TIMEOUT, CdpClient, Event};
use crate::page::lock;
use crate::page_idle::{Slots, Watched};
use crate::relay::Relay;
use crate::service::{BrowserService, InUse};
use crate::tabs::Tabs;
use crate::typing::PersonTyping;
use papote_core::plugin::browser::screencast::{
    CastAction, CastSettings, FrameMeta, FrameSink, Pacer, RelayInput, Screencasts, StreamId,
    Watching,
};
use papote_core::plugin::browser::{BrowserFailure, PageOwner, Size};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use tokio::time::Instant;

/// What a cast's task sends the browser, in order.
#[derive(Debug)]
enum Command {
    /// The owner's page is now this session's.
    Attach(CdpClient, String),
    /// That session's page is gone.
    Detach(String),
    /// Start, stop or acknowledge, on the current page.
    Act(CastAction),
}

#[derive(Default)]
struct State {
    pacer: Pacer,
    /// The session of the page being cast, while one is open.
    session: Option<String>,
    /// Keeps the engine from its idle stop while someone watches.
    in_use: Option<InUse>,
    /// When the last viewer left: a conversation's page counts its idle time from then too.
    ended: Option<Instant>,
}

/// One owner's cast: its pacing, its viewers' sinks and its command task, and the
/// relay of the person's input to the same page (piece 10).
pub(crate) struct Cast {
    state: Mutex<State>,
    sinks: Mutex<HashMap<StreamId, Arc<dyn FrameSink>>>,
    commands: mpsc::UnboundedSender<Command>,
    service: BrowserService,
    relay: Relay,
}

impl Cast {
    /// A cast no viewer can find: [`Casts::of`] makes an owner's; a throwaway page that no
    /// owner has ([`crate::check`]) takes one that never streams.
    pub(crate) fn new(service: BrowserService) -> Arc<Self> {
        let (commands, queue) = mpsc::unbounded_channel();
        tokio::spawn(run(queue));
        Arc::new(Self {
            state: Mutex::new(State::default()),
            sinks: Mutex::new(HashMap::new()),
            commands,
            service,
            relay: Relay::new(),
        })
    }

    /// When the person last typed in this owner's page (their keys relayed over a stream).
    pub(crate) fn typing(&self) -> PersonTyping {
        self.relay.typing()
    }

    /// The owner's page is now `session` of `client`: cast it when watched.
    pub(crate) fn attached(&self, client: &CdpClient, session: &str) {
        let actions = {
            let mut state = lock(&self.state);
            state.session = Some(session.to_owned());
            let _ = self
                .commands
                .send(Command::Attach(client.clone(), session.to_owned()));
            self.relay.attached(client, session);
            state.pacer.attached()
        };
        self.run(actions);
    }

    /// The page of `session` is gone; nothing when the owner already has another.
    pub(crate) fn detached(&self, session: &str) {
        let actions = {
            let mut state = lock(&self.state);
            if state.session.as_deref() != Some(session) {
                return;
            }
            state.session = None;
            let _ = self.commands.send(Command::Detach(session.to_owned()));
            self.relay.detached(session);
            state.pacer.detached()
        };
        self.run(actions);
    }

    /// A `Page.screencastFrame` event of `session`'s page.
    pub(crate) fn on_frame(&self, session: &str, event: Event) {
        let Some((cast_session, data, meta)) = frame_of(event) else {
            return;
        };
        let actions = {
            let mut state = lock(&self.state);
            if state.session.as_deref() != Some(session) {
                return;
            }
            state.pacer.frame(cast_session, data, meta)
        };
        self.run(actions);
    }

    fn join(&self, stream: StreamId, settings: CastSettings, sink: Arc<dyn FrameSink>) -> bool {
        lock(&self.sinks).insert(stream, sink);
        let (actions, live) = {
            let mut state = lock(&self.state);
            if state.in_use.is_none() {
                state.in_use = Some(self.service.hold());
            }
            (state.pacer.join(stream, settings), state.pacer.live())
        };
        self.run(actions);
        live
    }

    fn leave(&self, stream: StreamId) -> bool {
        let actions = {
            let mut state = lock(&self.state);
            if !state.pacer.has(stream) {
                return false;
            }
            let actions = state.pacer.leave(stream);
            if !state.pacer.watched() {
                state.in_use = None;
                state.ended = Some(Instant::now());
            }
            actions
        };
        lock(&self.sinks).remove(&stream);
        self.run(actions);
        true
    }

    fn ack(&self, stream: StreamId, frame: u64) -> bool {
        let actions = lock(&self.state).pacer.ack(stream, frame);
        match actions {
            Some(actions) => {
                self.run(actions);
                true
            }
            None => false,
        }
    }

    /// Whether a viewer watches, and since when none does.
    fn watched(&self) -> Watched {
        let state = lock(&self.state);
        match (state.pacer.watched(), state.ended) {
            (true, _) => Watched::Now,
            (false, Some(ended)) => Watched::Ended(ended),
            (false, None) => Watched::Never,
        }
    }

    /// Whether the cast can be forgotten: no page and nobody watching.
    fn idle(&self) -> bool {
        let state = lock(&self.state);
        !state.pacer.live() && !state.pacer.watched()
    }

    /// Does `actions`: frames to the sinks, commands to the task. A sink that is gone leaves.
    fn run(&self, actions: Vec<CastAction>) {
        let mut gone = Vec::new();
        for action in actions {
            match action {
                CastAction::Send(stream, frame) => {
                    let sink = lock(&self.sinks).get(&stream).cloned();
                    if sink.is_some_and(|s| !s.frame(stream, &frame)) {
                        gone.push(stream);
                    }
                }
                CastAction::Live(stream, live) => {
                    let sink = lock(&self.sinks).get(&stream).cloned();
                    if sink.is_some_and(|s| !s.live(stream, live)) {
                        gone.push(stream);
                    }
                }
                other => {
                    let _ = self.commands.send(Command::Act(other));
                }
            }
        }
        for stream in gone {
            self.leave(stream);
        }
    }
}

/// Sends a cast's commands to the browser, one after another, until the cast is dropped. A
/// command the browser refuses (its page just closed) is dropped: the page's end detaches it.
async fn run(mut queue: mpsc::UnboundedReceiver<Command>) {
    let mut page: Option<(CdpClient, String)> = None;
    while let Some(command) = queue.recv().await {
        let (method, params) = match command {
            Command::Attach(client, session) => {
                page = Some((client, session));
                continue;
            }
            Command::Detach(session) => {
                if page.as_ref().is_some_and(|(_, s)| *s == session) {
                    page = None;
                }
                continue;
            }
            Command::Act(CastAction::Start(s)) => (
                "Page.startScreencast",
                json!({
                    "format": "jpeg",
                    "quality": s.quality,
                    "maxWidth": s.max_width,
                    "maxHeight": s.max_height,
                    "everyNthFrame": 1,
                }),
            ),
            Command::Act(CastAction::Stop) => ("Page.stopScreencast", json!({})),
            Command::Act(CastAction::AckBrowser(id)) => {
                ("Page.screencastFrameAck", json!({ "sessionId": id }))
            }
            Command::Act(_) => continue,
        };
        if let Some((client, session)) = page.as_ref() {
            let _ = client
                .call(Some(session), method, params, CALL_TIMEOUT)
                .await;
        }
    }
}

#[cfg(test)]
#[path = "screencast_follow_tests.rs"]
mod follow_tests;

/// A `Page.screencastFrame` event's cast session, image (base64, taken without a copy of the
/// event) and metadata.
fn frame_of(mut event: Event) -> Option<(i64, Arc<str>, FrameMeta)> {
    let session = event.params.get("sessionId").and_then(Value::as_i64)?;
    let Value::String(data) = event.params.get_mut("data").map(Value::take)? else {
        return None;
    };
    let meta = event
        .params
        .get_mut("metadata")
        .map(Value::take)
        .and_then(|m| serde_json::from_value(m).ok())
        .unwrap_or_default();
    Some((session, Arc::from(data), meta))
}

/// Every owner's cast, and which owner each stream watches.
pub(crate) struct Casts {
    service: BrowserService,
    /// The person's tabs: a stream of `Person` watches the active one.
    tabs: Arc<Tabs>,
    /// The pages' slots, whose size the person's stream sets ([`Casts::follow`]).
    slots: Slots,
    casts: Mutex<HashMap<PageOwner, Arc<Cast>>>,
    streams: Mutex<HashMap<StreamId, PageOwner>>,
    /// The agents' pages the person holds (piece 13), and the stream that took each over.
    taken: Mutex<HashMap<PageOwner, StreamId>>,
    next: AtomicU64,
    /// How many size changes of a viewer's box hold a tab's slot now ([`Casts::resizing`]).
    resizing: Arc<AtomicUsize>,
}

/// A size change holding a slot: counted until it is dropped.
struct Resizing(Arc<AtomicUsize>);

impl Resizing {
    fn start(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(count.clone())
    }
}

impl Drop for Resizing {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Casts {
    pub(crate) fn new(service: BrowserService, tabs: Arc<Tabs>, slots: Slots) -> Self {
        Self {
            service,
            tabs,
            slots,
            casts: Mutex::new(HashMap::new()),
            streams: Mutex::new(HashMap::new()),
            taken: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
            resizing: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// How many size changes of a viewer's box are in flight: each holds its tab's slot, asking
    /// the browser to resize a page, until the browser answers or [`crate::ops::PERSON_SETTLE`]
    /// passes. What a test reads to know the slot
    /// is held before it measures the calls that must not wait on it.
    pub(crate) fn resizing(&self) -> usize {
        self.resizing.load(Ordering::SeqCst)
    }

    /// `from`'s page goes on as `to`'s (a conversation's page adopted as a tab): its cast, its
    /// viewers and the person's hold on it follow, so a stream watching it keeps its frames.
    pub(crate) fn rekey(&self, from: &PageOwner, to: &PageOwner) {
        let mut casts = lock(&self.casts);
        if let Some(cast) = casts.remove(from) {
            casts.insert(to.clone(), cast);
        }
        drop(casts);
        for owner in lock(&self.streams).values_mut().filter(|o| *o == from) {
            *owner = to.clone();
        }
        let mut taken = lock(&self.taken);
        if let Some(stream) = taken.remove(from) {
            taken.insert(to.clone(), stream);
        }
    }

    /// Whether the person holds `owner`'s page: its agent's calls wait (`page-in-use`).
    pub(crate) fn is_taken(&self, owner: &PageOwner) -> bool {
        lock(&self.taken).contains_key(owner)
    }

    /// `owner`'s cast, made when it has none.
    pub(crate) fn of(&self, owner: &PageOwner) -> Arc<Cast> {
        lock(&self.casts)
            .entry(owner.clone())
            .or_insert_with(|| Cast::new(self.service.clone()))
            .clone()
    }

    /// Whether a stream watches `owner`'s page, and since when none does.
    pub(crate) fn watched(&self, owner: &PageOwner) -> Watched {
        let cast = lock(&self.casts).get(owner).cloned();
        cast.map_or(Watched::Never, |c| c.watched())
    }

    /// Forgets `owner`'s cast when it has no page and nobody watches.
    pub(crate) fn tidy(&self, owner: &PageOwner) {
        let mut casts = lock(&self.casts);
        if casts.get(owner).is_some_and(|c| c.idle()) {
            casts.remove(owner);
        }
    }

    /// Sets the viewport of the person's own page `owner` (a numbered tab) to `size`, once the
    /// slot is free: its next page is made at it too. No reload, and nothing when the page is
    /// already that size. Never for an agent's page, which keeps the size its agent set. Calls
    /// of one slot are served in order, so a restart at another size lands after the first.
    fn follow(&self, owner: &PageOwner, size: Size) {
        if !matches!(owner, PageOwner::Tab(_)) {
            return;
        }
        let slot = lock(&self.slots).entry(owner.clone()).or_default().clone();
        let resizing = self.resizing.clone();
        tokio::spawn(async move {
            let mut slot = slot.lock().await;
            slot.size = size;
            if let Some(page) = slot.open_page()
                && page.size != size
            {
                // Bounded: a page that is loading another site holds the size until it commits,
                // and every call of the tab (its close too) waits on this slot meanwhile. A page
                // that closed meanwhile is dropped with its stream's end.
                let _counted = Resizing::start(&resizing);
                page.follow_size(size, crate::ops::PERSON_SETTLE).await;
            }
        });
    }

    fn cast_of(&self, stream: StreamId) -> Option<(PageOwner, Arc<Cast>)> {
        let owner = lock(&self.streams).get(&stream).cloned()?;
        let cast = lock(&self.casts).get(&owner).cloned()?;
        Some((owner, cast))
    }
}

impl Screencasts for Casts {
    fn watch(
        &self,
        page: PageOwner,
        settings: CastSettings,
        sink: Arc<dyn FrameSink>,
    ) -> Result<Watching, BrowserFailure> {
        // The person's page is the active tab: the stream watches that one.
        let page = self.tabs.resolve(&page, true);
        let stream = StreamId(self.next.fetch_add(1, Ordering::Relaxed));
        lock(&self.streams).insert(stream, page.clone());
        if let Some(size) = settings.viewport {
            self.follow(&page, size);
        }
        let live = self.of(&page).join(stream, settings, sink);
        Ok(Watching { stream, live })
    }

    fn ack(&self, stream: StreamId, frame: u64) -> bool {
        self.cast_of(stream)
            .is_some_and(|(_, cast)| cast.ack(stream, frame))
    }

    fn stop(&self, stream: StreamId) -> bool {
        let Some((owner, cast)) = self.cast_of(stream) else {
            return false;
        };
        lock(&self.streams).remove(&stream);
        // A stopped stream releases what it held, so an agent is never left waiting.
        lock(&self.taken).retain(|_, s| *s != stream);
        let left = cast.leave(stream);
        self.tidy(&owner);
        left
    }

    fn input(&self, stream: StreamId, input: RelayInput) -> Result<(), BrowserFailure> {
        let (_, cast) = self
            .cast_of(stream)
            .ok_or_else(|| BrowserFailure::Failed(format!("{stream} is not running")))?;
        cast.relay.push(input)
    }

    fn take_over(&self, stream: StreamId, on: bool) -> Result<bool, BrowserFailure> {
        let owner = lock(&self.streams)
            .get(&stream)
            .cloned()
            .ok_or_else(|| BrowserFailure::Failed(format!("{stream} is not running")))?;
        if owner.is_person() {
            return Err(BrowserFailure::Invalid(
                "the person's own page takes their input already: there is nothing to take over"
                    .into(),
            ));
        }
        let mut taken = lock(&self.taken);
        match (on, taken.get(&owner).copied()) {
            (true, Some(other)) if other != stream => Err(BrowserFailure::Failed(
                "this page is already taken over in another window".into(),
            )),
            (true, _) => {
                taken.insert(owner, stream);
                Ok(true)
            }
            (false, Some(held)) if held == stream => {
                taken.remove(&owner);
                Ok(false)
            }
            (false, _) => Ok(false),
        }
    }

    fn holds_page(&self, stream: StreamId) -> bool {
        lock(&self.taken).values().any(|s| *s == stream)
    }
}
