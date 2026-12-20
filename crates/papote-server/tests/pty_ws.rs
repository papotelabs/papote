//! The `pty.*` wire, stream half, over the WebSocket (wiki: Terminal widget, Attaching;
//! Terminal plugin, step 9): who may attach, the snapshot then live output, a resume with
//! `from`, flow control, and the seat given up on detach and on disconnect. The sessions are
//! real shells (`cmd` on Windows, `/bin/sh` elsewhere), created straight in the server's
//! registry as the plugin's `terminal.create` would.

use crate::common;

use base64::Engine as _;
use common::*;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::names::PluginId;
use papote_plugin_host::{Catalog, Sandbox};
use papote_store_sqlite::SqliteStore;
use papote_terminal::emulator::TermSize;
use papote_terminal::profiles::{Profile, ProfileId, ProfileSource};
use papote_terminal::session::{
    Caller, FLOW_PAUSE_BYTES, FLOW_PAUSE_MESSAGES, FLOW_RESUME_BYTES, FLOW_RESUME_MESSAGES, Limits,
    NewSession, Owner, Session, Share,
};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

pub(crate) const LIMIT: Duration = Duration::from_secs(20);

/// A plugin folder `id` granted `terminal`, with one tab, `terminal`; no backend.
fn plugin(root: &Path, id: &str) {
    let dir = root.join(id);
    std::fs::create_dir_all(dir.join("views")).unwrap();
    std::fs::write(dir.join("views/tab.js"), "export {};").unwrap();
    let manifest = json!({
        "id": id, "name": id, "version": "1.0.0", "api": 1,
        "permissions": { "host": ["terminal"] },
        "contribute": { "shell.tab": [
            { "id": "terminal", "title": "Terminal", "view": "views/tab.js" },
        ] },
    });
    std::fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();
}

/// A server with the plugins `term` and `other` added to `default`, whose sandbox binds the
/// terminals (no plugin here has a backend, so the runner is never started).
pub(crate) async fn server(tmp: &Path) -> Server {
    let plugins = tmp.join("plugins");
    plugin(&plugins, "term");
    plugin(&plugins, "other");
    let (catalog, warnings) = Catalog::load(&[plugins]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sandbox = Sandbox {
        runner: tmp.join("no-runner"),
        app_data: tmp.join("app"),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    start_on_in(store, catalog, Some(sandbox)).await
}

fn shell_argv() -> Vec<String> {
    if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        vec![format!(r"{root}\System32\cmd.exe"), "/D".into()]
    } else {
        vec!["/bin/sh".into()]
    }
}

/// A shell session of plugin `term` in `default`.
pub(crate) async fn session(server: &Server) -> Arc<Session> {
    let new = NewSession {
        profile: Profile {
            id: ProfileId::new("test"),
            name: "Test".into(),
            icon: "terminal".into(),
            argv: shell_argv(),
            env: Default::default(),
            source: ProfileSource::Custom,
        },
        cwd: std::env::temp_dir(),
        size: TermSize::new(80, 25),
        owner: Owner::Person,
        name: None,
        share: Share::None,
    };
    let ws = WorkspaceSlug::parse("default").unwrap();
    let plugin = PluginId::parse("term").unwrap();
    let sessions = server
        .app
        .terminals
        .as_ref()
        .unwrap()
        .sessions(&ws, &plugin);
    tokio::time::timeout(LIMIT, sessions.create(new, Limits::default()))
        .await
        .unwrap()
        .unwrap()
}

/// A client that said hello and shows a view of `plugin`.
pub(crate) async fn client(port: u16, plugin: &str) -> Client {
    let mut c = Client::connect(port).await;
    c.hello().await;
    let opened = c
        .call(
            "plugin.viewOpened",
            json!({ "workspace": "default", "plugin": plugin }),
        )
        .await;
    assert!(opened.get("error").is_none(), "{opened}");
    c
}

pub(crate) fn attach(plugin: &str, view: &str, session: &str, from: Option<u64>) -> Value {
    let mut p = json!({ "workspace": "default", "plugin": plugin, "view": view,
        "session": session, "cols": 80, "rows": 25, "mode": "hold" });
    if let Some(from) = from {
        p["from"] = json!(from);
    }
    p
}

/// The next `pty.*` notification, in the order sent; other messages are kept.
pub(crate) async fn next_pty(c: &mut Client) -> Value {
    let is_pty = |m: &Value| m["method"].as_str().is_some_and(|m| m.starts_with("pty."));
    if let Some(i) = c.notes.iter().position(is_pty) {
        return c.notes.remove(i).unwrap();
    }
    loop {
        let msg = c.recv_within(LIMIT).await;
        if is_pty(&msg) {
            return msg;
        }
        c.notes.push_back(msg);
    }
}

pub(crate) fn bytes_of(data: &Value) -> Vec<u8> {
    let text = data["params"]["data"].as_str().unwrap();
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .unwrap()
}

/// The start of a stream: its chunks until `pty.replayed`, which must name `seq`.
pub(crate) async fn start(c: &mut Client, seq: u64) -> Vec<Value> {
    let mut chunks = Vec::new();
    loop {
        let m = next_pty(c).await;
        match m["method"].as_str().unwrap() {
            "pty.data" => chunks.push(m),
            "pty.replayed" => {
                assert_eq!(m["params"]["seq"], seq, "{m}");
                return chunks;
            }
            other => panic!("{other} during the start: {m}"),
        }
    }
}

/// Live output from `seq` until it holds `needle`: in order, nothing missed or doubled.
pub(crate) async fn live_until(c: &mut Client, mut seq: u64, needle: &str) -> u64 {
    let mut text = Vec::new();
    while !String::from_utf8_lossy(&text).contains(needle) {
        let m = next_pty(c).await;
        if m["method"] != "pty.data" {
            continue;
        }
        assert_eq!(m["params"]["seq"], seq, "contiguous: {m}");
        assert!(m["params"].get("snapshot").is_none(), "live: {m}");
        let bytes = bytes_of(&m);
        seq += bytes.len() as u64;
        text.extend(bytes);
    }
    seq
}

pub(crate) async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let waited = tokio::time::timeout(LIMIT, async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(waited.is_ok(), "timed out waiting for {what}");
}

pub(crate) fn code(reply: &Value) -> i64 {
    reply["error"]["code"]
        .as_i64()
        .unwrap_or_else(|| panic!("{reply}"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_a_connection_showing_the_plugins_view_attaches_to_its_own_sessions() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let id = session.id().to_string();

    let mut bare = Client::connect(server.port).await;
    bare.hello().await;
    let r = bare
        .call(
            "pty.attach",
            attach("term", "shell.tab:terminal", &id, None),
        )
        .await;
    assert_eq!(code(&r), -32001, "no view of the plugin open: {r}");
    assert!(
        r["error"]["message"]
            .as_str()
            .unwrap()
            .contains("shows no view")
    );

    let mut other = client(server.port, "other").await;
    let r = other
        .call(
            "pty.attach",
            attach("other", "shell.tab:terminal", &id, None),
        )
        .await;
    assert_eq!(code(&r), -32001, "another plugin's session: {r}");
    let r = other
        .call(
            "pty.attach",
            attach("term", "shell.tab:terminal", &id, None),
        )
        .await;
    assert_eq!(code(&r), -32001, "a view of another plugin: {r}");

    let mut c = client(server.port, "term").await;
    let r = c
        .call("pty.attach", attach("term", "shell.tab:forged", &id, None))
        .await;
    assert_eq!(code(&r), -32602, "an undeclared view: {r}");
    let ghost = "t_01HZX3K9Q4M7T2B8C5D6E7F8G9";
    let r = c
        .call(
            "pty.attach",
            attach("term", "shell.tab:terminal", ghost, None),
        )
        .await;
    assert_eq!(code(&r), -32001, "{r}");
    assert_eq!(session.seats(), 0, "no refusal took a seat");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_attach_gets_the_snapshot_then_live_output_and_a_resume_gets_the_ring() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let id = session.id().to_string();
    let mut c = client(server.port, "term").await;

    let r = c
        .call(
            "pty.attach",
            attach("term", "shell.tab:terminal", &id, None),
        )
        .await;
    let result = &r["result"];
    assert!(
        c.notes.iter().all(|m| m["method"] != "pty.data"),
        "the answer first"
    );
    assert_eq!(result["holder"], true, "{r}");
    assert_eq!(result["state"], "running");
    assert_eq!(
        (result["cols"].as_u64(), result["rows"].as_u64()),
        (Some(80), Some(25))
    );
    let stream = result["stream"].clone();
    let seq = result["seq"].as_u64().unwrap();
    let snapshot = start(&mut c, seq).await;
    assert!(!snapshot.is_empty());
    assert!(
        snapshot
            .iter()
            .all(|m| m["params"]["snapshot"] == true && m["params"]["seq"] == seq)
    );
    assert!(snapshot.iter().all(|m| m["params"]["stream"] == stream));
    assert!(
        bytes_of(&snapshot[0]).starts_with(b"\x1bc"),
        "a snapshot begins with ESC c"
    );

    session_write(&session, "echo papote-one\r").await;
    let end = live_until(&mut c, seq, "papote-one").await;

    // A second widget resumes from an offset the ring holds: the bytes from there, not a
    // snapshot, then live.
    let mut again = client(server.port, "term").await;
    let r = again
        .call(
            "pty.attach",
            attach("term", "shell.tab:terminal", &id, Some(seq)),
        )
        .await;
    assert_eq!(r["result"]["holder"], false, "the first widget holds");
    let resumed_at = r["result"]["seq"].as_u64().unwrap();
    let replay = start(&mut again, resumed_at).await;
    let mut at = seq;
    for chunk in &replay {
        assert!(chunk["params"].get("snapshot").is_none());
        assert_eq!(chunk["params"]["seq"], at);
        at += bytes_of(chunk).len() as u64;
    }
    assert_eq!(at, resumed_at);
    assert!(resumed_at >= end);

    // An offset the ring does not hold gets the snapshot instead.
    let r = again
        .call(
            "pty.attach",
            attach(
                "term",
                "shell.tab:terminal",
                &id,
                Some(resumed_at + 1_000_000),
            ),
        )
        .await;
    let fallback = start(&mut again, r["result"]["seq"].as_u64().unwrap()).await;
    // Live output of the stream it replaces (a prompt printed late) may come first.
    let new_stream = &r["result"]["stream"];
    assert!(
        fallback
            .iter()
            .filter(|m| m["params"]["stream"] == *new_stream)
            .all(|m| m["params"]["snapshot"] == true),
        "{fallback:?}"
    );
    assert!(
        fallback
            .iter()
            .any(|m| m["params"]["stream"] == *new_stream),
        "{fallback:?}"
    );
}

pub(crate) async fn session_write(session: &Session, text: &str) {
    // The agents' path: `pty.input` is tested in `pty_input_ws`.
    let caller = Caller::Person;
    session.write_as(&caller, text.as_bytes()).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_widget_that_does_not_ack_stops_the_reader_until_it_acks() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let id = session.id().to_string();
    let mut c = client(server.port, "term").await;
    let r = c
        .call(
            "pty.attach",
            attach("term", "shell.tab:terminal", &id, None),
        )
        .await;
    let stream = r["result"]["stream"].clone();
    let seq = r["result"]["seq"].as_u64().unwrap();
    start(&mut c, seq).await;

    let file = tmp.path().join("flood.txt");
    let mut text = String::new();
    for n in 0..80_000 {
        text.push_str(&format!(
            "flood line {n:06} ........................................\n"
        ));
    }
    std::fs::write(&file, text).unwrap();
    let print = if cfg!(windows) { "type" } else { "cat" };
    session_write(&session, &format!("{print} \"{}\"\r", file.display())).await;
    until("the reader to stop", || session.reading_paused()).await;

    // Acks what arrived, until the reader goes on.
    let mut parsed = seq;
    let mut messages = 0;
    let deadline = tokio::time::Instant::now() + LIMIT;
    while session.reading_paused() {
        assert!(tokio::time::Instant::now() < deadline, "never resumed");
        let m = next_pty(&mut c).await;
        if m["method"] == "pty.data" {
            parsed = m["params"]["seq"].as_u64().unwrap() + bytes_of(&m).len() as u64;
            messages += 1;
            let acked = c
                .call("pty.ack", json!({ "stream": stream, "seq": parsed }))
                .await;
            assert!(acked.get("error").is_none(), "{acked}");
        }
    }
    // Resumed once the acks came back under both lower marks: within 256 KiB of the end, past
    // 1 MiB from the start; or within 64 messages, past 256 (the reader stops on the first limit
    // reached: on a slow machine ConPTY hands `type`'s output over in chunks of a few KiB).
    assert!(
        parsed - seq >= FLOW_PAUSE_BYTES - FLOW_RESUME_BYTES
            || messages > FLOW_PAUSE_MESSAGES - FLOW_RESUME_MESSAGES,
        "{} bytes in {messages} messages",
        parsed - seq
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_detach_and_a_closed_connection_give_the_seat_up() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let id = session.id().to_string();
    let mut c = client(server.port, "term").await;
    let r = c
        .call(
            "pty.attach",
            attach("term", "shell.tab:terminal", &id, None),
        )
        .await;
    let stream = r["result"]["stream"].clone();
    assert_eq!(session.seats(), 1);
    assert!(session.holder().is_some());

    let mut stranger = client(server.port, "term").await;
    let r = stranger
        .call("pty.detach", json!({ "stream": stream }))
        .await;
    assert_eq!(code(&r), -32001, "another connection's stream: {r}");
    let r = stranger
        .call("pty.ack", json!({ "stream": stream, "seq": 1 }))
        .await;
    assert_eq!(code(&r), -32001, "{r}");

    let r = c.call("pty.detach", json!({ "stream": stream })).await;
    assert!(r.get("error").is_none(), "{r}");
    until("the seat to go", || session.seats() == 0).await;
    assert!(session.holder().is_none());
    let r = c
        .call("pty.ack", json!({ "stream": stream, "seq": 1 }))
        .await;
    assert_eq!(code(&r), -32001, "a detached stream: {r}");

    let r = c
        .call(
            "pty.attach",
            attach("term", "shell.tab:terminal", &id, None),
        )
        .await;
    assert!(r.get("error").is_none(), "{r}");
    assert_eq!(session.seats(), 1);
    drop(c);
    until("the seat to go with the connection", || {
        session.seats() == 0
    })
    .await;
    until("no stream left", || server.app.pty.count() == 0).await;
}
