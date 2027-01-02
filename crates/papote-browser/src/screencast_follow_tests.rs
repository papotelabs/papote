//! The person's page follows the size of its stream's box; an agent's page never does. The test
//! plays the browser over `test_pipe`: no engine, no network.

use super::*;
use crate::page::Page;
use crate::resolve::{Resolver, system_lookup};
use crate::test_pipe::{Reads, Writes, client};
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::screencast::{CastSettings, ColorScheme, Frame};
use papote_core::plugin::browser::{PageAccess, TabId};
use serde_json::json;
use std::time::Duration;
use tokio::io::AsyncBufReadExt;
use tokio::io::AsyncWriteExt;

const SET_SIZE: &str = "Emulation.setDeviceMetricsOverride";

/// What the fake browser was told: the session (empty for the browser itself), method, params.
type Told = mpsc::UnboundedReceiver<(String, String, Value)>;

/// A viewer that takes nothing.
struct Nobody;

impl FrameSink for Nobody {
    fn frame(&self, _: StreamId, _: &Frame) -> bool {
        true
    }

    fn live(&self, _: StreamId, _: bool) -> bool {
        true
    }
}

/// Answers each command with an empty result (a target, a session or a frame tree where one is
/// asked for) and tells `told` first, until the pipe closes.
async fn browser(
    mut reads: Reads,
    mut writes: Writes,
    told: mpsc::UnboundedSender<(String, String, Value)>,
) {
    let mut targets = 0;
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        if !matches!(reads.read_until(0, &mut bytes).await, Ok(n) if n > 0) {
            return;
        }
        bytes.pop();
        let Ok(command) = serde_json::from_slice::<Value>(&bytes) else {
            return;
        };
        let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        let method = text(&command["method"]);
        let result = match method.as_str() {
            "Target.createTarget" => {
                targets += 1;
                json!({ "targetId": format!("T{targets}") })
            }
            "Target.attachToTarget" => {
                json!({ "sessionId": format!("S-{}", text(&command["params"]["targetId"])) })
            }
            "Page.getFrameTree" => json!({ "frameTree": { "frame": { "id": "MAIN" } } }),
            "Page.addScriptToEvaluateOnNewDocument" => json!({ "identifier": "1" }),
            _ => json!({}),
        };
        let _ = told.send((
            text(&command["sessionId"]),
            method,
            command["params"].clone(),
        ));
        let mut answer = json!({ "id": command["id"], "result": result })
            .to_string()
            .into_bytes();
        answer.push(0);
        if writes.write_all(&answer).await.is_err() {
            return;
        }
    }
}

/// The casts of a fake engine, its tabs and slots, and what its browser is told.
struct World {
    client: crate::client::CdpClient,
    casts: Casts,
    tabs: Arc<Tabs>,
    slots: Slots,
    told: Told,
    _pumps: crate::cdp::Pumps,
}

fn world() -> World {
    let (client, reads, writes, pumps) = client();
    let (tell, told) = mpsc::unbounded_channel();
    tokio::spawn(browser(reads, writes, tell));
    let service = crate::BrowserService::new(crate::EngineConfig::new(&std::env::temp_dir()));
    let tabs = Arc::new(Tabs::default());
    let slots = Slots::default();
    World {
        client,
        casts: Casts::new(service, tabs.clone(), slots.clone()),
        tabs,
        slots,
        told,
        _pumps: pumps,
    }
}

impl World {
    /// Opens a page for `owner` at the default size, and forgets what the browser was told while.
    async fn open(&mut self, owner: &PageOwner, access: PageAccess) -> String {
        let session = self.open_keeping(owner, access).await;
        while self.told.try_recv().is_ok() {}
        session
    }

    /// Opens a page for `owner` as [`World::open`], keeping what the browser is told.
    async fn open_keeping(&mut self, owner: &PageOwner, access: PageAccess) -> String {
        let cast = self.casts.of(owner);
        let resolver = Resolver::new(system_lookup());
        let page = Page::create(
            &self.client,
            Size::default(),
            access,
            cast.clone(),
            resolver,
        )
        .await
        .expect("a page");
        let session = page.session().to_owned();
        // As the pages do once a page is made.
        cast.attached(&self.client, &session);
        let slot = lock(&self.slots).entry(owner.clone()).or_default().clone();
        slot.lock().await.page = Some(page);
        session
    }

    /// The next size the browser is told to give a page: its session and size.
    async fn next_size(&mut self) -> (String, Size) {
        loop {
            let (session, method, params) =
                tokio::time::timeout(Duration::from_secs(5), self.told.recv())
                    .await
                    .expect("the browser is told in time")
                    .expect("the pipe is open");
            if method == SET_SIZE {
                let side = |k: &str| u32::try_from(params[k].as_u64().expect(k)).expect("a size");
                assert_eq!(params["deviceScaleFactor"], 1);
                return (
                    session,
                    Size {
                        width: side("width"),
                        height: side("height"),
                    },
                );
            }
        }
    }

    /// Every size the browser has been told since, without waiting.
    fn sizes_told(&mut self) -> Vec<String> {
        let mut sessions = Vec::new();
        while let Ok((session, method, _)) = self.told.try_recv() {
            if method == SET_SIZE {
                sessions.push(session);
            }
        }
        sessions
    }

    async fn size_kept(&self, owner: &PageOwner) -> (Size, Option<Size>) {
        let slot = lock(&self.slots).get(owner).cloned().expect("a slot");
        let slot = slot.lock().await;
        (slot.size, slot.page.as_ref().map(|p| p.size))
    }

    /// What the browser is told next of `methods`: the session, method and params.
    async fn next_of(&mut self, methods: &[&str]) -> (String, String, Value) {
        loop {
            let told = tokio::time::timeout(Duration::from_secs(5), self.told.recv())
                .await
                .expect("the browser is told in time")
                .expect("the pipe is open");
            if methods.contains(&told.1.as_str()) {
                return told;
            }
        }
    }

    /// The person's active tab, made when there is none (as the first stream or `open` does).
    fn person_tab(&self) -> PageOwner {
        self.tabs
            .resolve(None, &PageOwner::Person, true)
            .expect("a tab")
    }

    fn watch(&self, owner: PageOwner, settings: CastSettings) -> StreamId {
        self.casts
            .watch(owner, settings, Arc::new(Nobody))
            .expect("a stream")
            .stream
    }
}

fn agent() -> PageOwner {
    PageOwner::Conversation(ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8G1").expect("an id"))
}

fn box_of(width: u32, height: u32, ratio: f64) -> CastSettings {
    CastSettings::new(width, height, None)
        .expect("settings")
        .following(ratio)
}

#[tokio::test]
async fn the_persons_page_takes_its_streams_size_in_css_pixels_and_again_on_a_restart() {
    let mut world = world();
    let tab = world.person_tab();
    let session = world.open(&tab, PageAccess::Unrestricted).await;
    assert_eq!(world.size_kept(&tab).await.1, Some(Size::default()));

    // A box of 893×863 CSS pixels at ratio 2: the frame asks 1786×1726, the page takes 893×863.
    let first = world.watch(PageOwner::Person, box_of(1786, 1726, 2.0));
    let (told, size) = world.next_size().await;
    assert_eq!(
        (told.as_str(), size),
        (
            session.as_str(),
            Size {
                width: 893,
                height: 863
            }
        )
    );
    let (slot_size, page_size) = world.size_kept(&tab).await;
    assert_eq!(
        (slot_size, page_size),
        (size, Some(size)),
        "kept for its next page"
    );

    // The same size again asks nothing; another size, after the first stream stopped, does.
    assert!(world.casts.stop(first));
    world.watch(PageOwner::Person, box_of(1786, 1726, 2.0));
    let second = world.watch(PageOwner::Tab(TabId(1)), box_of(1200, 1000, 1.0));
    assert_eq!(
        world.next_size().await,
        (
            session.clone(),
            Size {
                width: 1200,
                height: 1000
            }
        )
    );
    assert!(world.casts.stop(second));
    assert_eq!(
        world.size_kept(&tab).await.1,
        Some(Size {
            width: 1200,
            height: 1000
        })
    );
}

#[tokio::test]
async fn a_stream_that_asks_no_following_leaves_the_page_as_it_is() {
    let mut world = world();
    let tab = world.person_tab();
    world.open(&tab, PageAccess::Unrestricted).await;
    let plain = CastSettings::new(1786, 1726, None).expect("settings");
    world.watch(PageOwner::Person, plain);
    // A later stream that follows is served after: the first told nothing.
    world.watch(PageOwner::Person, box_of(640, 480, 1.0));
    assert_eq!(
        world.next_size().await.1,
        Size {
            width: 640,
            height: 480
        }
    );
    assert!(world.sizes_told().is_empty());
}

#[tokio::test]
async fn an_agents_page_keeps_its_size_while_the_person_watches_it() {
    let mut world = world();
    let tab = world.person_tab();
    let person = world.open(&tab, PageAccess::Unrestricted).await;
    let agents = world
        .open(&agent(), PageAccess::Limited(Default::default()))
        .await;
    assert_ne!(person, agents);

    world.watch(agent(), box_of(1786, 1726, 2.0));
    // The person's own stream is served after the agent's: by then the agent's would have been.
    world.watch(PageOwner::Person, box_of(1200, 1000, 1.0));
    let (told, size) = world.next_size().await;
    assert_eq!(
        (told.as_str(), size),
        (
            person.as_str(),
            Size {
                width: 1200,
                height: 1000
            }
        )
    );
    assert!(
        world.sizes_told().is_empty(),
        "nothing was told to the agent's page"
    );
    let kept = world.size_kept(&agent()).await;
    assert_eq!(kept, (Size::default(), Some(Size::default())));
}

const SET_MEDIA: &str = "Emulation.setEmulatedMedia";
const START: &str = "Page.startScreencast";

fn themed(scheme: ColorScheme) -> CastSettings {
    CastSettings::new(640, 480, None)
        .expect("settings")
        .themed(Some(scheme))
}

fn scheme_of(params: &Value) -> Value {
    assert_eq!(params["features"][0]["name"], "prefers-color-scheme");
    params["features"][0]["value"].clone()
}

#[tokio::test]
async fn a_tab_streamed_in_a_theme_prefers_it_before_its_frames_and_on_its_next_page() {
    let mut world = world();
    let tab = world.person_tab();
    let session = world.open(&tab, PageAccess::Unrestricted).await;

    world.watch(PageOwner::Person, themed(ColorScheme::Light));
    let (told, method, params) = world.next_of(&[SET_MEDIA, START]).await;
    assert_eq!(
        (told.as_str(), method.as_str()),
        (session.as_str(), SET_MEDIA)
    );
    assert_eq!(scheme_of(&params), "light");

    // Its page replaced (the idle stop, a crash): the new one prefers it too.
    let again = world.open_keeping(&tab, PageAccess::Unrestricted).await;
    assert_ne!(again, session);
    let (told, _, params) = world.next_of(&[SET_MEDIA]).await;
    assert_eq!((told, scheme_of(&params)), (again.clone(), json!("light")));

    // Papote turned dark: the stream started again says so; a start naming none asks nothing.
    world.watch(PageOwner::Person, themed(ColorScheme::Dark));
    let (told, _, params) = world.next_of(&[SET_MEDIA]).await;
    assert_eq!((told, scheme_of(&params)), (again, json!("dark")));
    let plain = CastSettings::new(640, 480, None).expect("settings");
    world.watch(PageOwner::Person, plain);
    world.watch(PageOwner::Person, themed(ColorScheme::Light));
    let (_, _, params) = world.next_of(&[SET_MEDIA]).await;
    assert_eq!(scheme_of(&params), "light", "the plain start told nothing");
}

#[tokio::test]
async fn an_agents_page_keeps_its_scheme_while_the_person_watches_it() {
    let mut world = world();
    let tab = world.person_tab();
    let person = world.open(&tab, PageAccess::Unrestricted).await;
    world
        .open(&agent(), PageAccess::Limited(Default::default()))
        .await;
    world.watch(agent(), themed(ColorScheme::Dark));
    // The person's own stream is served after the agent's: by then the agent's would have been.
    world.watch(PageOwner::Person, themed(ColorScheme::Light));
    let (told, _, params) = world.next_of(&[SET_MEDIA]).await;
    assert_eq!((told, scheme_of(&params)), (person, json!("light")));
}
