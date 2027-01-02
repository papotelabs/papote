//! Hostile `screencast.*` calls over the WebSocket, against a fake browser (no Chromium needed):
//! params of the wrong shape, input out of range, a stream that is not this connection's or
//! never was, input to an agent's page, acknowledgements and stops out of order, a connection
//! that closes with its streams open, and a stream whose plugin may no longer watch. Each is
//! refused with its code, the browser never hears what was refused, and a closed connection's
//! streams are stopped.

use crate::common;
use crate::screencast_ws::plugin;

use common::{Client, start_stores_bare};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::browser::screencast::{
    CastSettings, ColorScheme, Frame, FrameMeta, FrameSink, RelayInput, Screencasts, StreamId,
    Watching,
};
use papote_core::plugin::browser::{BrowserFailure, PageOwner};
use papote_core::plugin::names::PluginId;
use papote_plugin_host::Catalog;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What the fake browser was asked.
#[derive(Default)]
struct Seen {
    next: u64,
    running: BTreeMap<u64, (PageOwner, Arc<dyn FrameSink>)>,
    held: Vec<u64>,
    inputs: Vec<u64>,
    stopped: Vec<u64>,
    /// The colour scheme each start asked for, in order.
    schemes: Vec<Option<ColorScheme>>,
    /// The workspace each start was made for, in order.
    workspaces: Vec<String>,
}

/// A browser whose every page is open: a stream sends one frame at once, takes input while
/// running, and the person may take over an agent's page.
#[derive(Default)]
struct FakeBrowser(Mutex<Seen>);

impl FakeBrowser {
    fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.0.lock().unwrap()
    }
}

impl Screencasts for FakeBrowser {
    fn watch(
        &self,
        page: PageOwner,
        settings: CastSettings,
        sink: Arc<dyn FrameSink>,
    ) -> Result<Watching, BrowserFailure> {
        let stream = {
            let mut seen = self.seen();
            seen.schemes.push(settings.color_scheme);
            seen.next += 1;
            let n = seen.next;
            seen.running.insert(n, (page, sink.clone()));
            StreamId(n)
        };
        let frame = Frame {
            number: 1,
            data: Arc::from("/9j/"),
            meta: FrameMeta::default(),
        };
        sink.frame(stream, &frame);
        sink.live(stream, true);
        Ok(Watching { stream, live: true })
    }

    fn watch_for(
        &self,
        workspace: &WorkspaceSlug,
        page: PageOwner,
        settings: CastSettings,
        sink: Arc<dyn FrameSink>,
    ) -> Result<Watching, BrowserFailure> {
        self.seen().workspaces.push(workspace.to_string());
        self.watch(page, settings, sink)
    }

    fn ack(&self, stream: StreamId, _frame: u64) -> bool {
        self.seen().running.contains_key(&stream.0)
    }

    fn stop(&self, stream: StreamId) -> bool {
        let mut seen = self.seen();
        seen.stopped.push(stream.0);
        seen.held.retain(|s| *s != stream.0);
        seen.running.remove(&stream.0).is_some()
    }

    fn input(&self, stream: StreamId, _input: RelayInput) -> Result<(), BrowserFailure> {
        let mut seen = self.seen();
        if !seen.running.contains_key(&stream.0) {
            return Err(BrowserFailure::Failed("not running".into()));
        }
        seen.inputs.push(stream.0);
        Ok(())
    }

    fn take_over(&self, stream: StreamId, on: bool) -> Result<bool, BrowserFailure> {
        let mut seen = self.seen();
        match seen.running.get(&stream.0) {
            Some((PageOwner::Conversation(_), _)) => {}
            Some((PageOwner::Person | PageOwner::Tab(_), _)) => {
                return Err(BrowserFailure::Failed("the person's page is theirs".into()));
            }
            None => return Err(BrowserFailure::Failed("not running".into())),
        }
        seen.held.retain(|s| *s != stream.0);
        if on {
            seen.held.push(stream.0);
        }
        Ok(on)
    }

    fn holds_page(&self, stream: StreamId) -> bool {
        self.seen().held.contains(&stream.0)
    }
}

pub(crate) struct Setup {
    _tmp: tempfile::TempDir,
    pub(crate) server: common::Server,
    browser: Arc<FakeBrowser>,
}

/// A server whose browser is a fake, with `viewer` (granted the person's browser) added.
pub(crate) async fn setup() -> Setup {
    let tmp = tempfile::tempdir().unwrap();
    let plugins = tmp.path().join("plugins");
    plugin(
        &plugins,
        "viewer",
        json!({ "host": ["browser", "browser.person"] }),
    );
    let (catalog, warnings) = Catalog::load(&[plugins]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let browser = Arc::new(FakeBrowser::default());
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.screencasts = browser.clone();
    let server = start_stores_bare(stores, catalog).await;
    let default = WorkspaceSlug::parse("default").unwrap();
    let plugins = &server.app.plugins;
    let id = PluginId::parse("viewer").unwrap().to_string();
    let plan = plugins.add_plan(&default, &id).await.unwrap();
    plugins.add(&default, &id, &plan).await.unwrap();
    Setup {
        _tmp: tmp,
        server,
        browser,
    }
}

pub(crate) async fn client(port: u16) -> Client {
    let mut c = Client::connect(port).await;
    c.hello().await;
    c
}

pub(crate) fn start(page: Value) -> Value {
    crate::screencast_ws::start("viewer", "shell.tab:browser", page)
}

/// Starts a stream of `page`; its id, its first frame read.
pub(crate) async fn watch(c: &mut Client, page: Value) -> u64 {
    let r = c.call("screencast.start", start(page)).await;
    assert_eq!(r["result"]["live"], true, "{r}");
    let stream = r["result"]["stream"].as_u64().unwrap();
    let frame = c.notification("screencast.frame").await;
    assert_eq!(frame["params"]["stream"], stream, "{frame}");
    assert_eq!(frame["params"]["mime"], "image/jpeg");
    stream
}

pub(crate) fn code(reply: &Value) -> i64 {
    reply["error"]["code"]
        .as_i64()
        .unwrap_or_else(|| panic!("{reply}"))
}

pub(crate) fn mouse(stream: u64, x: f64, y: f64) -> Value {
    json!({ "stream": stream, "kind": "move", "x": x, "y": y })
}

#[tokio::test]
async fn screencast_params_of_the_wrong_shape_or_out_of_range_are_invalid() {
    let s = setup().await;
    let mut c = client(s.server.port).await;
    let stream = watch(&mut c, json!("person")).await;
    let cases = [
        ("screencast.start", json!({})),
        (
            "screencast.start",
            json!({ "workspace": "default", "plugin": "viewer" }),
        ),
        ("screencast.start", {
            let mut p = start(json!("person"));
            p["maxHeight"] = json!(-1);
            p
        }),
        ("screencast.start", {
            let mut p = start(json!("person"));
            p["quality"] = json!(1000);
            p
        }),
        ("screencast.start", {
            let mut p = start(json!("person"));
            p["colorScheme"] = json!("sepia");
            p
        }),
        (
            "screencast.start",
            start(json!({ "conversation": "../../etc" })),
        ),
        ("screencast.start", start(json!("everyone"))),
        ("screencast.ack", json!({ "stream": "one", "frame": 1 })),
        ("screencast.ack", json!({ "stream": stream, "frame": -1 })),
        ("screencast.stop", json!({ "stream": stream, "now": true })),
        ("screencast.takeOver", json!({ "stream": stream })),
        (
            "screencast.mouse",
            json!({ "stream": stream, "kind": "teleport", "x": 1, "y": 1 }),
        ),
        ("screencast.mouse", mouse(stream, -1.0, 5.0)),
        ("screencast.mouse", mouse(stream, 1e12, 5.0)),
        (
            "screencast.mouse",
            json!({ "stream": stream, "kind": "move", "x": "1", "y": 1 }),
        ),
        (
            "screencast.key",
            json!({ "stream": stream, "kind": "down", "key": "" }),
        ),
        (
            "screencast.key",
            json!({ "stream": stream, "kind": "down", "key": "a".repeat(1000) }),
        ),
        (
            "screencast.key",
            json!({ "stream": stream, "kind": "down", "key": "a", "location": 9 }),
        ),
        ("screencast.text", json!({ "stream": stream, "text": "" })),
        (
            "screencast.text",
            json!({ "stream": stream, "text": "x".repeat(1_000_000) }),
        ),
    ];
    for (method, params) in cases {
        let reply = c.call(method, params.clone()).await;
        assert_eq!(code(&reply), -32602, "{method} {params}: {reply}");
    }
    assert!(
        s.browser.seen().inputs.is_empty(),
        "refused input reached the page"
    );
    // The stream still works.
    let ok = c.call("screencast.mouse", mouse(stream, 10.0, 10.0)).await;
    assert_eq!(ok["result"], json!({}), "{ok}");
    assert_eq!(s.browser.seen().inputs, [stream]);
}

#[tokio::test]
async fn a_start_passes_on_the_theme_it_names_and_nothing_when_it_names_none() {
    let s = setup().await;
    let mut c = client(s.server.port).await;
    watch(&mut c, json!("person")).await;
    for scheme in ["light", "dark"] {
        let mut p = start(json!("person"));
        p["colorScheme"] = json!(scheme);
        let r = c.call("screencast.start", p).await;
        assert!(r.get("error").is_none(), "{r}");
    }
    let schemes = s.browser.seen().schemes.clone();
    assert_eq!(
        schemes,
        [None, Some(ColorScheme::Light), Some(ColorScheme::Dark)]
    );
    // Each for the workspace it was allowed in, whose tabs alone it may show.
    assert_eq!(s.browser.seen().workspaces, ["default"; 3]);
}

#[tokio::test]
async fn a_stream_is_only_its_connections_and_only_while_it_runs() {
    let s = setup().await;
    let mut c = client(s.server.port).await;
    let mut other = client(s.server.port).await;
    let stream = watch(&mut c, json!("person")).await;

    // Another connection, a stream that never was, a huge id: not found, and nothing reaches
    // the page.
    for (who, id) in [(1, stream), (0, 9_999), (0, u64::MAX)] {
        let conn = if who == 1 { &mut other } else { &mut c };
        for (method, params) in [
            ("screencast.ack", json!({ "stream": id, "frame": 1 })),
            ("screencast.mouse", mouse(id, 1.0, 1.0)),
            (
                "screencast.key",
                json!({ "stream": id, "kind": "down", "key": "a" }),
            ),
            ("screencast.text", json!({ "stream": id, "text": "hi" })),
            ("screencast.takeOver", json!({ "stream": id, "on": true })),
            ("screencast.stop", json!({ "stream": id })),
        ] {
            let reply = conn.call(method, params).await;
            assert_eq!(code(&reply), -32001, "{method} {id}: {reply}");
        }
    }
    assert!(s.browser.seen().inputs.is_empty());
    assert!(s.browser.seen().stopped.is_empty(), "another stopped it");

    // In order: ack, input, stop; then everything after the stop is not found.
    let ack = c
        .call("screencast.ack", json!({ "stream": stream, "frame": 1 }))
        .await;
    assert_eq!(ack["result"], json!({}), "{ack}");
    let key = json!({ "stream": stream, "kind": "down", "key": "Enter", "code": "Enter" });
    assert_eq!(c.call("screencast.key", key).await["result"], json!({}));
    let text = json!({ "stream": stream, "text": "héllo" });
    assert_eq!(c.call("screencast.text", text).await["result"], json!({}));
    let stop = c.call("screencast.stop", json!({ "stream": stream })).await;
    assert_eq!(stop["result"]["stopped"], true, "{stop}");
    let again = c.call("screencast.stop", json!({ "stream": stream })).await;
    assert_eq!(code(&again), -32001, "{again}");
    let late = c
        .call("screencast.ack", json!({ "stream": stream, "frame": 2 }))
        .await;
    assert_eq!(code(&late), -32001, "{late}");
    let late = c.call("screencast.mouse", mouse(stream, 1.0, 1.0)).await;
    assert_eq!(code(&late), -32001, "{late}");
    assert_eq!(s.browser.seen().inputs.len(), 2);
}

#[tokio::test]
async fn an_agents_page_takes_input_only_once_taken_over() {
    let s = setup().await;
    let mut c = client(s.server.port).await;
    let conversation = c.create().await;
    let stream = watch(&mut c, json!({ "conversation": conversation })).await;

    let refused = c.call("screencast.mouse", mouse(stream, 5.0, 5.0)).await;
    assert_eq!(code(&refused), -32002, "{refused}");
    let text = json!({ "stream": stream, "text": "rm -rf /" });
    assert_eq!(code(&c.call("screencast.text", text.clone()).await), -32002);
    assert!(s.browser.seen().inputs.is_empty());

    let taken = c
        .call(
            "screencast.takeOver",
            json!({ "stream": stream, "on": true }),
        )
        .await;
    assert_eq!(taken["result"]["held"], true, "{taken}");
    assert_eq!(
        c.call("screencast.text", text.clone()).await["result"],
        json!({})
    );
    let released = c
        .call(
            "screencast.takeOver",
            json!({ "stream": stream, "on": false }),
        )
        .await;
    assert_eq!(released["result"]["held"], false, "{released}");
    assert_eq!(code(&c.call("screencast.text", text).await), -32002);
    assert_eq!(s.browser.seen().inputs, [stream]);

    // The person's own page is not taken over: the browser's refusal is a conflict.
    let mine = watch(&mut c, json!("person")).await;
    let r = c
        .call("screencast.takeOver", json!({ "stream": mine, "on": true }))
        .await;
    assert_eq!(code(&r), -32002, "{r}");
}

#[tokio::test]
async fn a_closed_connection_stops_its_streams_and_only_its_own() {
    let s = setup().await;
    let mut c = client(s.server.port).await;
    let mut other = client(s.server.port).await;
    let mine = watch(&mut c, json!("person")).await;
    let theirs = watch(&mut other, json!("person")).await;
    let flood: Vec<u64> = {
        let mut ids = Vec::new();
        for _ in 0..20 {
            ids.push(c.send("screencast.mouse", mouse(mine, 3.0, 4.0)).await);
        }
        ids
    };
    // Gone mid-flood, without a close frame.
    drop(c);
    drop(flood);
    for _ in 0..100 {
        if s.browser.seen().stopped.contains(&mine) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let stopped = s.browser.seen().stopped.clone();
    assert!(stopped.contains(&mine), "{stopped:?}");
    assert!(!stopped.contains(&theirs), "{stopped:?}");
    let ack = other
        .call("screencast.ack", json!({ "stream": theirs, "frame": 1 }))
        .await;
    assert_eq!(ack["result"], json!({}), "{ack}");
}

#[tokio::test]
async fn a_stream_ends_once_its_plugin_may_no_longer_watch() {
    let s = setup().await;
    let mut c = client(s.server.port).await;
    let acked = watch(&mut c, json!("person")).await;
    let typed = watch(&mut c, json!("person")).await;

    // The `browser` grant taken back: input is refused at once and the stream stopped.
    let revoke = json!({ "workspace": "default", "plugin": "viewer",
        "permissions": { "host": ["browser"] } });
    let revoked = c.call("plugin.revoke", revoke).await;
    assert!(revoked.get("error").is_none(), "{revoked}");
    let late = c.call("screencast.mouse", mouse(typed, 1.0, 1.0)).await;
    assert_eq!(code(&late), -32001, "{late}");
    assert!(s.browser.seen().stopped.contains(&typed));

    // The plugin removed: the next acknowledgement past the re-check's interval stops it too.
    let default = WorkspaceSlug::parse("default").unwrap();
    s.server
        .app
        .plugins
        .remove(&default, "viewer")
        .await
        .unwrap();
    // `RECHECK_EVERY` is 1 s.
    tokio::time::sleep(Duration::from_millis(1_050)).await;
    let late = c
        .call("screencast.ack", json!({ "stream": acked, "frame": 1 }))
        .await;
    assert_eq!(code(&late), -32001, "{late}");
    assert!(s.browser.seen().stopped.contains(&acked));
    assert!(s.browser.seen().inputs.is_empty());
}
