//! The Dashboard's Diagnostics panel's handlers (`diagnosticsPanel`, `startServer`) and the
//! event `diagnostics.changed`: what the plugin saw of rust-analyzer, without the panel ever
//! starting it or asking it anything.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use papote_language_server_plugin::testing::{Asked, FakeHost, Wire, fake, output, server_says};
use papote_plugin_common::host::{Host, Pipe};
use papote_plugin_common::lsp::encode;
use papote_plugin_sdk::programs::{Request, RunError};
use papote_plugin_sdk::{Outbox, Plugin, ToolCall};
use serde_json::{Value, json};

use crate::plugin::{CHANGED, PANEL, RustPlugin, START};
use papote_language_server_plugin::watch::Watch;

/// A plugin on a workspace with a Cargo project at C:/work/app and one fake rust-analyzer.
fn plugin() -> (RustPlugin, Rc<RefCell<Wire>>, Rc<RefCell<Asked>>) {
    let (pipe, wire) = fake(HashMap::new());
    let host = FakeHost::new(&[("Cargo.toml", "")]).programs(|_| output(Some(0), "C:/work/app/Cargo.toml\n")).server(pipe);
    let asked = Rc::clone(&host.asked);
    (RustPlugin::new(Box::new(host)), wire, asked)
}

fn call(plugin: &mut RustPlugin, method: &str, out: &mut Outbox) -> Value {
    plugin.handle(method, &json!({}), out).expect("answered")
}

/// The `diagnostics.changed` events sent, with their data.
fn events(out: &Outbox) -> Vec<Value> {
    out.messages()
        .iter()
        .map(|m| serde_json::from_str::<Value>(m).expect("JSON"))
        .filter(|m| m["method"] == "view.event" && m["params"]["name"] == CHANGED)
        .map(|m| m["params"]["data"].clone())
        .collect()
}

fn publish(wire: &Rc<RefCell<Wire>>, uri: &str, items: Value) {
    server_says(wire, json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri, "diagnostics": items } }));
}

fn item(line: u64, severity: u64, message: &str) -> Value {
    json!({ "range": { "start": { "line": line, "character": 0 }, "end": { "line": line, "character": 1 } }, "severity": severity, "message": message })
}

fn quiescent(wire: &Rc<RefCell<Wire>>, quiescent: bool) {
    server_says(wire, json!({ "jsonrpc": "2.0", "method": "experimental/serverStatus", "params": { "health": "ok", "quiescent": quiescent } }));
}

#[test]
fn the_panel_never_starts_rust_analyzer_nor_asks_it_anything() {
    let (mut plugin, wire, asked) = plugin();
    let mut out = Outbox::default();
    let answer = call(&mut plugin, PANEL, &mut out);
    assert_eq!(answer["state"], "notRunning");
    assert_eq!(answer["server"], "rust-analyzer");
    assert_eq!((answer["errors"].as_u64(), answer["warnings"].as_u64(), answer["problems"].as_array().map(Vec::len)), (Some(0), Some(0), Some(0)));
    assert!(asked.borrow().runs.is_empty() && asked.borrow().spawns.is_empty(), "nothing ran");

    call(&mut plugin, START, &mut out);
    let sent = wire.borrow().sent.len();
    for _ in 0..3 {
        call(&mut plugin, PANEL, &mut out);
    }
    assert_eq!(wire.borrow().sent.len(), sent, "the panel's reads send rust-analyzer nothing");
    assert_eq!(asked.borrow().spawns.len(), 1);
}

#[test]
fn start_starts_it_busy_until_quiescent_and_tells_the_views() {
    let (mut plugin, wire, _) = plugin();
    let mut out = Outbox::default();
    let answer = call(&mut plugin, START, &mut out);
    assert_eq!(answer["state"], "busy", "rust-analyzer is busy until it says it is quiescent");
    assert_eq!(answer["busy"], "indexing or checking");
    assert_eq!(events(&out).last().map(|e| e["state"].clone()), Some(json!("busy")));

    quiescent(&wire, true);
    let mut out = Outbox::default();
    plugin.timer("lsp", &mut out);
    assert_eq!(events(&out).last().map(|e| e["state"].clone()), Some(json!("running")));
    assert_eq!(call(&mut plugin, PANEL, &mut out)["state"], "running");
    // A second Start while it runs starts nothing.
    call(&mut plugin, START, &mut out);
}

#[test]
fn counts_and_lists_the_first_problems_errors_first_relative_to_the_project() {
    let (mut plugin, wire, _) = plugin();
    let mut out = Outbox::default();
    call(&mut plugin, START, &mut out);
    quiescent(&wire, true);
    publish(&wire, "file:///c%3A/work/app/src/b.rs", json!([item(9, 2, "unused variable"), item(3, 1, "mismatched types"), item(1, 4, "a hint")]));
    publish(
        &wire,
        "file:///C:/work/app/src/a.rs",
        json!([item(0, 2, "w1"), item(1, 2, "w2"), item(2, 2, "w3"), item(4, 1, "e1"), { "message": "no severity" }]),
    );
    publish(&wire, "file:///C:/Users/me/.rustup/lib.rs", json!([item(0, 1, "outside the project")]));
    plugin.timer("lsp", &mut out);

    let answer = call(&mut plugin, PANEL, &mut out);
    assert_eq!((answer["errors"].clone(), answer["warnings"].clone(), answer["files"].clone()), (json!(3), json!(4), json!(2)));
    let listed: Vec<(String, u64, String)> = answer["problems"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|p| {
            (
                format!("{}:{}", p["path"].as_str().unwrap_or_default(), p["line"]),
                p["line"].as_u64().unwrap_or(0),
                p["severity"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        listed.iter().map(|(at, _, severity)| format!("{severity} {at}")).collect::<Vec<_>>(),
        ["error src/a.rs:5", "error src/a.rs:1", "error src/b.rs:4", "warning src/a.rs:1", "warning src/a.rs:2"]
    );
    assert_eq!(answer["problems"][1]["message"], "no severity", "no severity reads as an error, as the agent's tool says");

    // An empty list forgets the file's.
    publish(&wire, "file:///C:/work/app/src/a.rs", json!([]));
    plugin.timer("lsp", &mut out);
    let answer = call(&mut plugin, PANEL, &mut out);
    assert_eq!((answer["errors"].clone(), answer["warnings"].clone(), answer["files"].clone()), (json!(1), json!(1), json!(1)));
}

#[test]
fn progress_makes_it_busy_and_its_health_is_said() {
    let (mut plugin, wire, _) = plugin();
    let mut out = Outbox::default();
    call(&mut plugin, START, &mut out);
    quiescent(&wire, true);
    server_says(&wire, json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": 7, "value": { "kind": "begin", "title": "Indexing" } } }));
    plugin.timer("lsp", &mut out);
    assert_eq!(call(&mut plugin, PANEL, &mut out)["state"], "busy");
    server_says(&wire, json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": 7, "value": { "kind": "end" } } }));
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "experimental/serverStatus", "params": { "health": "warning", "quiescent": true, "message": " failed to load workspace " } }),
    );
    plugin.timer("lsp", &mut out);
    let answer = call(&mut plugin, PANEL, &mut out);
    assert_eq!(answer["state"], "running");
    assert_eq!(answer["health"], "warning: failed to load workspace");
}

fn progress(wire: &Rc<RefCell<Wire>>, token: &str, value: Value) {
    server_says(wire, json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": token, "value": value } }));
}

/// The `background.*` notifications sent on this thread since the last read, as `(method, params)`.
fn tray() -> Vec<(String, Value)> {
    let read = |line: &String| {
        let message: Value = serde_json::from_str(line).expect("JSON");
        (message["method"].as_str().unwrap_or_default().to_owned(), message["params"].clone())
    };
    papote_plugin_sdk::background::take_sent().iter().map(read).collect()
}

#[test]
fn rust_analyzer_is_in_the_tray_while_it_is_busy_with_what_it_works_on() {
    let (mut plugin, wire, _) = plugin();
    let mut out = Outbox::default();
    tray();
    call(&mut plugin, START, &mut out);
    let started = tray();
    assert_eq!(started.len(), 1, "{started:?}");
    assert_eq!(started[0].0, "background.begin");
    assert_eq!(started[0].1, json!({ "id": started[0].1["id"], "label": "rust-analyzer: indexing or checking" }));

    progress(&wire, "index", json!({ "kind": "begin", "title": "Indexing", "percentage": 0 }));
    progress(&wire, "index", json!({ "kind": "report", "message": "12/48 (core)", "percentage": 25 }));
    plugin.timer("lsp", &mut out);
    let indexing = tray();
    let id = &started[0].1["id"];
    assert_eq!(
        indexing.iter().map(|(_, params)| params.clone()).collect::<Vec<_>>(),
        [json!({ "id": id, "detail": "Indexing: 12/48 (core)" }), json!({ "id": id, "progress": 0.25 })]
    );
    plugin.timer("lsp", &mut out);
    assert!(tray().is_empty(), "nothing new, nothing told");

    // Work that says no percentage after work that did: the same activity, its old figure cleared.
    progress(&wire, "index", json!({ "kind": "end" }));
    progress(&wire, "check", json!({ "kind": "begin", "title": "cargo check" }));
    plugin.timer("lsp", &mut out);
    let checking = tray();
    assert!(checking.iter().all(|(method, _)| method == "background.update"), "{checking:?}");
    assert_eq!(
        checking.iter().map(|(_, params)| params.clone()).collect::<Vec<_>>(),
        [json!({ "id": id, "detail": "cargo check" }), json!({ "id": id, "progress": null })]
    );

    progress(&wire, "check", json!({ "kind": "end" }));
    quiescent(&wire, true);
    plugin.timer("lsp", &mut out);
    let idle = tray();
    assert_eq!(idle.len(), 1, "{idle:?}");
    assert_eq!((idle[0].0.as_str(), &idle[0].1["id"]), ("background.end", id));
}

#[test]
fn a_server_that_stops_while_busy_leaves_the_tray() {
    let (mut plugin, wire, _) = plugin();
    let mut out = Outbox::default();
    tray();
    call(&mut plugin, START, &mut out);
    wire.borrow_mut().ended = true;
    plugin.timer("lsp", &mut out);
    assert_eq!(tray().iter().map(|(method, _)| method.as_str()).collect::<Vec<_>>(), ["background.begin", "background.end"]);
}

#[test]
fn a_start_that_fails_says_why_and_a_missing_program_reads_as_not_installed() {
    let mut plugin = RustPlugin::new(Box::new(FakeHost::new(&[])));
    let mut out = Outbox::default();
    let answer = call(&mut plugin, START, &mut out);
    assert_eq!(answer["state"], "failed");
    assert!(answer["reason"].as_str().unwrap_or_default().contains("no Cargo.toml"), "{answer}");
    assert_eq!(events(&out).last().map(|e| e["state"].clone()), Some(json!("failed")));

    // cargo is not there: FakeHost's programs answer program-missing.
    let mut plugin = RustPlugin::new(Box::new(FakeHost::new(&[("Cargo.toml", "")])));
    let answer = call(&mut plugin, START, &mut out);
    assert_eq!(answer["state"], "missing");
    assert!(answer["reason"].as_str().unwrap_or_default().contains("cargo"), "{answer}");

    // rust-analyzer is not there: cargo finds the project, the spawn finds nothing.
    let host = FakeHost::new(&[("Cargo.toml", "")]).programs(|_| output(Some(0), "C:/work/app/Cargo.toml\n"));
    let mut plugin = RustPlugin::new(Box::new(host));
    let status = ToolCall { name: "status", arguments: &json!({}), meta: &Value::Null };
    // A tool's answer stands alone: it says first what was not found, then what to do.
    assert_eq!(plugin.call_tool(status, &mut out).map(|_| ()).expect_err("no rust-analyzer"), crate::server::NO_SERVER);
    let answer = call(&mut plugin, PANEL, &mut out);
    assert_eq!(answer["state"], "missing");
    // The panel's title says rust-analyzer is not installed: its reason starts with the remedy.
    assert_eq!(
        answer["reason"],
        "Install it with rustup: `rustup component add rust-analyzer`. Then press Detect again under What it may touch in Settings › Plugins › Rust, then press Retry."
    );

    // cargo is not granted (or blocked): nothing is missing, the start failed, and its reason says what to press.
    let refused = FakeHost::new(&[("Cargo.toml", "")]).programs(|request| Err(RunError::NotGranted(request.program.clone())));
    let mut plugin = RustPlugin::new(Box::new(refused));
    let answer = call(&mut plugin, START, &mut out);
    assert_eq!(answer["state"], "failed");
    assert!(answer["reason"].as_str().unwrap_or_default().starts_with("cargo is not granted to Rust: press Grant again"), "{answer}");
}

#[test]
fn an_editor_call_that_fails_for_another_reason_is_no_failed_start() {
    let mut plugin = RustPlugin::new(Box::new(FakeHost::new(&[])));
    let mut out = Outbox::default();
    assert!(plugin.handle("noSuchHandler", &json!({}), &mut out).is_err());
    assert!(plugin.handle("diagnostics", &json!({ "args": { "path": "/etc/x.rs", "rev": 1 } }), &mut out).is_err());
    assert_eq!(call(&mut plugin, PANEL, &mut out)["state"], "notRunning");
    // A Rust file: the start's own failure is said.
    assert!(plugin.handle("diagnostics", &json!({ "args": { "path": "src/a.rs", "rev": 1 } }), &mut out).is_err());
    assert_eq!(call(&mut plugin, PANEL, &mut out)["state"], "failed");
}

#[test]
fn a_stopped_server_drops_its_problems_and_the_views_hear_it() {
    let (mut plugin, wire, _) = plugin();
    let mut out = Outbox::default();
    plugin.settings(&json!({ "trustBuildScripts": true }), &mut out);
    call(&mut plugin, START, &mut out);
    publish(&wire, "file:///C:/work/app/src/a.rs", json!([item(0, 1, "e")]));
    plugin.timer("lsp", &mut out);
    assert_eq!(call(&mut plugin, PANEL, &mut out)["errors"], 1);

    let mut out = Outbox::default();
    plugin.settings(&json!({ "trustBuildScripts": false }), &mut out);
    let told = events(&out);
    assert_eq!(told.last().map(|e| (e["state"].clone(), e["errors"].clone())), Some((json!("notRunning"), json!(0))));
    assert!(wire.borrow().ended);
}

#[test]
fn a_server_that_exits_reads_as_not_running() {
    let (mut plugin, wire, _) = plugin();
    let mut out = Outbox::default();
    call(&mut plugin, START, &mut out);
    wire.borrow_mut().ended = true;
    plugin.timer("lsp", &mut out);
    assert_eq!(call(&mut plugin, PANEL, &mut out)["state"], "notRunning");
}

/// A server spawned through a watched host, as the session would, with `initialize` written.
fn watched_server() -> (Watch, Box<dyn Pipe>, Rc<RefCell<Wire>>) {
    let (pipe, wire) = fake(HashMap::new());
    let (mut host, watch) = Watch::host(Box::new(FakeHost::new(&[]).server(pipe)), false);
    let mut server = host.spawn(&Request::new("rust-analyzer", Vec::<String>::new())).expect("spawned");
    let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "rootUri": "file:///C:/work/app" } });
    server.write(&encode(&initialize)).expect("written");
    (watch, server, wire)
}

/// Reads all the server wrote: the fake hands out 97 bytes a read.
fn drain(server: &mut Box<dyn Pipe>) {
    while server.read(1 << 20, 0).is_some_and(|bytes| !bytes.is_empty()) {}
}

#[test]
fn a_change_within_the_second_is_held_back_and_a_new_state_is_told_at_once() {
    let at = Instant::now();
    let (watch, mut server, wire) = watched_server();
    assert!(watch.running());
    assert!(watch.should_tell(at), "started: a new state");
    assert!(!watch.should_tell(at), "nothing changed since");
    publish(&wire, "file:///C:/work/app/a.rs", json!([item(0, 1, "e")]));
    drain(&mut server);
    assert!(!watch.should_tell(at + Duration::from_millis(500)), "the same state, within the second");
    assert!(watch.should_tell(at + Duration::from_millis(1000)), "held back, then told");
    server.kill();
    assert!(!watch.running());
    assert!(watch.should_tell(at + Duration::from_millis(1010)), "stopped: a new state, told at once");
}

#[test]
fn long_messages_are_cut_and_a_broken_stream_is_read_no_further() {
    let (watch, mut server, wire) = watched_server();
    publish(&wire, "file:///C:/work/app/a.rs", json!([item(0, 1, &"é".repeat(400))]));
    drain(&mut server);
    let message = watch.panel("s", "busy")["problems"][0]["message"].as_str().map(|m| m.chars().count());
    assert_eq!(message, Some(301), "300 characters and an ellipsis");

    wire.borrow_mut().pending.extend_from_slice(b"Content-Length: 3\r\n\r\nabc");
    publish(&wire, "file:///C:/work/app/b.rs", json!([item(0, 1, "e")]));
    drain(&mut server);
    assert_eq!(watch.panel("s", "busy")["files"], 1, "nothing read past the broken frame");
}

#[test]
fn a_spawn_that_finds_no_program_is_noted_as_missing() {
    let (mut host, watch) = Watch::host(Box::new(FakeHost::new(&[])), false);
    watch.before_call();
    assert!(host.spawn(&Request::new("rust-analyzer", Vec::<String>::new())).is_err());
    watch.after_call::<()>(&Err("rust-analyzer was not found".to_owned()));
    assert_eq!(watch.panel("rust-analyzer", "busy")["state"], "missing");
    assert!(matches!(host.run(&Request::new("cargo", ["x"])), Err(RunError::ProgramMissing(_))));
    assert_eq!(host.read("Cargo.toml").ok(), None);
    assert!(!host.exists("Cargo.toml") && host.env("HOME").is_none() && host.project_file().is_none());
}
