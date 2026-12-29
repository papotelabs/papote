//! The Dashboard's Diagnostics panel's handlers (`diagnosticsPanel`, `startServer`) and the
//! event `diagnostics.changed`: what the plugin saw of typescript-language-server, without the
//! panel ever starting it or asking it anything. The shared `watch` is the Rust plugin's too,
//! whose tests also cover the event's pacing and a broken stream.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use papote_language_server_plugin::testing::{Asked, FakeHost, Wire, fake, output, server_says};
use papote_language_server_plugin::watch::Watch;
use papote_plugin_common::host::Host;
use papote_plugin_common::lsp::encode;
use papote_plugin_sdk::programs::{Request, RunError};
use papote_plugin_sdk::{Outbox, Plugin, ToolCall};
use serde_json::{Value, json};

use crate::plugin::{CHANGED, PANEL, START, TypeScriptPlugin};

/// The probe's answer: a global install of the server and of TypeScript, the project at C:/work/app.
fn found() -> String {
    json!({ "root": "C:\\work\\app", "server": "C:/npm/node_modules/typescript-language-server/lib/cli.mjs", "tsserver": "C:/npm/node_modules/typescript/lib/tsserver.js" })
        .to_string()
}

/// A plugin whose probe answers `probe`, with one fake server.
fn plugin_probing(probe: String) -> (TypeScriptPlugin, Rc<RefCell<Wire>>, Rc<RefCell<Asked>>) {
    let (pipe, wire) = fake(HashMap::new());
    let host = FakeHost::new(&[]).programs(move |_| output(Some(0), &probe)).server(pipe);
    let asked = Rc::clone(&host.asked);
    (TypeScriptPlugin::new(Box::new(host)), wire, asked)
}

fn plugin() -> (TypeScriptPlugin, Rc<RefCell<Wire>>, Rc<RefCell<Asked>>) {
    plugin_probing(found())
}

fn call(plugin: &mut TypeScriptPlugin, method: &str, out: &mut Outbox) -> Value {
    plugin.handle(method, &json!({}), out).expect("answered")
}

/// The states the `diagnostics.changed` events sent said.
fn told(out: &Outbox) -> Vec<Value> {
    out.messages()
        .iter()
        .map(|m| serde_json::from_str::<Value>(m).expect("JSON"))
        .filter(|m| m["method"] == "view.event" && m["params"]["name"] == CHANGED)
        .map(|m| m["params"]["data"]["state"].clone())
        .collect()
}

fn publish(wire: &Rc<RefCell<Wire>>, uri: &str, items: Value) {
    server_says(wire, json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri, "diagnostics": items } }));
}

fn item(line: u64, severity: u64, message: &str) -> Value {
    json!({ "range": { "start": { "line": line, "character": 0 }, "end": { "line": line, "character": 1 } }, "severity": severity, "message": message })
}

#[test]
fn the_panel_never_starts_the_server_and_start_does() {
    let (mut plugin, wire, asked) = plugin();
    let mut out = Outbox::default();
    let answer = call(&mut plugin, PANEL, &mut out);
    assert_eq!((answer["state"].clone(), answer["server"].clone()), (json!("notRunning"), json!("typescript-language-server")));
    assert!(asked.borrow().runs.is_empty() && asked.borrow().spawns.is_empty(), "no probe, no server");

    let answer = call(&mut plugin, START, &mut out);
    assert_eq!(answer["state"], "running", "tsserver reports no serverStatus: running once initialised");
    assert_eq!(answer["busy"], "loading the project");
    assert_eq!(told(&out), [json!("running")]);
    let sent = wire.borrow().sent.len();
    call(&mut plugin, PANEL, &mut out);
    call(&mut plugin, START, &mut out);
    assert_eq!(wire.borrow().sent.len(), sent, "reads and a second Start send the server nothing");
    assert_eq!(asked.borrow().spawns.len(), 1);
}

#[test]
fn lists_the_open_files_problems_errors_first_and_is_busy_while_loading() {
    let (mut plugin, wire, _) = plugin();
    let mut out = Outbox::default();
    call(&mut plugin, START, &mut out);
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": "load", "value": { "kind": "begin", "title": "Initializing JS/TS language features" } } }),
    );
    publish(
        &wire,
        "file:///C:/work/app/src/main.ts",
        json!([item(2, 2, "'x' is declared but never used."), item(7, 1, "Type 'string' is not assignable to type 'number'.")]),
    );
    publish(&wire, "file:///C:/work/app/node_modules/x/index.d.ts", json!([item(0, 1, "in node_modules, still the workspace's")]));
    publish(&wire, "file:///C:/npm/lib.d.ts", json!([item(0, 1, "outside")]));
    plugin.timer("lsp", &mut out);
    let answer = call(&mut plugin, PANEL, &mut out);
    assert_eq!(answer["state"], "busy");
    assert_eq!((answer["errors"].clone(), answer["warnings"].clone(), answer["files"].clone()), (json!(2), json!(1), json!(2)));
    let at: Vec<String> = answer["problems"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|p| format!("{} {}:{}", p["severity"].as_str().unwrap_or_default(), p["path"].as_str().unwrap_or_default(), p["line"]))
        .collect();
    assert_eq!(at, ["error node_modules/x/index.d.ts:1", "error src/main.ts:8", "warning src/main.ts:3"]);

    server_says(&wire, json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": "load", "value": { "kind": "end" } } }));
    let mut out = Outbox::default();
    plugin.timer("lsp", &mut out);
    assert_eq!(told(&out), [json!("running")]);
}

#[test]
fn the_project_being_loaded_is_in_the_tray_and_an_idle_server_is_not() {
    let tray = || -> Vec<Value> { papote_plugin_sdk::background::take_sent().iter().map(|line| serde_json::from_str(line).expect("JSON")).collect() };
    let (mut plugin, wire, _) = plugin();
    let mut out = Outbox::default();
    tray();
    call(&mut plugin, START, &mut out);
    assert!(tray().is_empty(), "running, not busy: nothing to show");

    let load = |value: Value| json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": "load", "value": value } });
    server_says(&wire, load(json!({ "kind": "begin", "title": "Initializing JS/TS language features" })));
    plugin.timer("lsp", &mut out);
    let loading = tray();
    assert_eq!(loading.len(), 1, "{loading:?}");
    let id = loading[0]["params"]["id"].clone();
    assert_eq!(loading[0]["method"], "background.begin");
    assert_eq!(
        loading[0]["params"],
        json!({ "id": id, "label": "typescript-language-server: loading the project", "detail": "Initializing JS/TS language features" })
    );

    server_says(&wire, load(json!({ "kind": "end" })));
    plugin.timer("lsp", &mut out);
    let loaded = tray();
    assert_eq!(loaded.len(), 1, "{loaded:?}");
    assert_eq!((&loaded[0]["method"], &loaded[0]["params"]["id"]), (&json!("background.end"), &id));
}

#[test]
fn a_server_or_typescript_not_found_reads_as_not_installed() {
    let mut out = Outbox::default();
    // The probe finds no server.
    let (mut plugin, _, _) = plugin_probing(json!({ "root": "C:\\work\\app" }).to_string());
    let answer = call(&mut plugin, START, &mut out);
    assert_eq!(answer["state"], "missing");
    // The panel's title says the server is not installed: its reason starts with the remedy.
    assert_eq!(
        answer["reason"],
        "Install it with TypeScript, globally: `npm install -g typescript-language-server typescript`. Then press Detect again under What it may touch in Settings › Plugins › TypeScript, then press Retry."
    );
    assert_eq!(told(&out).last(), Some(&json!("missing")));
    // A tool's answer stands alone: it says first what was not found.
    let status = ToolCall { name: "status", arguments: &json!({}), meta: &Value::Null };
    assert_eq!(plugin.call_tool(status, &mut out).map(|_| ()).expect_err("no server"), crate::server::NO_SERVER);

    // It finds the server but no TypeScript beside it: the reason is whole, the title does not say it.
    let (mut plugin, _, _) = plugin_probing(json!({ "root": "C:\\work\\app", "server": "C:/npm/cli.mjs" }).to_string());
    let answer = call(&mut plugin, START, &mut out);
    assert_eq!((&answer["state"], &answer["reason"]), (&json!("missing"), &json!(crate::server::NO_TYPESCRIPT)));

    // node itself is not there: FakeHost's programs answer program-missing.
    let mut plugin = TypeScriptPlugin::new(Box::new(FakeHost::new(&[])));
    assert_eq!(call(&mut plugin, START, &mut out)["state"], "missing");

    // node is not granted: nothing is missing, the start failed, and its reason says what to press.
    let refused = FakeHost::new(&[]).programs(|request| Err(RunError::NotGranted(request.program.clone())));
    let mut plugin = TypeScriptPlugin::new(Box::new(refused));
    let answer = call(&mut plugin, START, &mut out);
    assert_eq!(answer["state"], "failed");
    assert!(answer["reason"].as_str().unwrap_or_default().starts_with("node is not granted to TypeScript: press Grant again"), "{answer}");
}

#[test]
fn another_failed_start_says_why() {
    let mut out = Outbox::default();
    let inside = json!({ "root": "C:\\work\\app", "server": "C:/work/app/node_modules/typescript-language-server/lib/cli.mjs" }).to_string();
    let (mut plugin, _, _) = plugin_probing(inside);
    let answer = call(&mut plugin, START, &mut out);
    assert_eq!(answer["state"], "failed");
    assert!(answer["reason"].as_str().unwrap_or_default().contains("inside the workspace"), "{answer}");
    // An editor call for a file that is not the server's is no failed start.
    assert!(plugin.handle("noSuchHandler", &json!({}), &mut out).is_err());
    assert_eq!(call(&mut plugin, PANEL, &mut out)["state"], "failed");
    assert!(plugin.handle("hover", &json!({ "args": { "path": "src/a.ts", "rev": 1, "line": 1, "col": 0 } }), &mut out).is_err());
    assert_eq!(call(&mut plugin, PANEL, &mut out)["state"], "failed");
}

#[test]
fn an_agents_call_that_starts_the_server_clears_a_failed_start() {
    // The first probe finds nothing; the second, after the person installed the server, does.
    let mut probes = vec![found(), json!({ "root": "C:\\work\\app" }).to_string()];
    let (pipe, _wire) = fake(HashMap::new());
    let host = FakeHost::new(&[]).programs(move |_| output(Some(0), &probes.pop().unwrap_or_default())).server(pipe);
    let mut plugin = TypeScriptPlugin::new(Box::new(host));
    let mut out = Outbox::default();
    assert_eq!(call(&mut plugin, START, &mut out)["state"], "missing");
    let status = ToolCall { name: "status", arguments: &json!({}), meta: &Value::Null };
    assert!(plugin.call_tool(status, &mut out).is_ok());
    let answer = call(&mut plugin, PANEL, &mut out);
    assert_eq!((answer["state"].clone(), answer["reason"].clone()), (json!("running"), Value::Null));
}

#[test]
fn a_restart_for_new_settings_is_told_and_drops_the_old_problems() {
    let (mut plugin, wire, _) = plugin();
    let mut out = Outbox::default();
    call(&mut plugin, START, &mut out);
    publish(&wire, "file:///C:/work/app/a.ts", json!([item(0, 1, "e")]));
    plugin.timer("lsp", &mut out);
    assert_eq!(call(&mut plugin, PANEL, &mut out)["errors"], 1);
    let mut out = Outbox::default();
    plugin.settings(&json!({ "tsserverMemory": 4096 }), &mut out);
    assert_eq!(told(&out), [json!("notRunning")]);
    assert_eq!(call(&mut plugin, PANEL, &mut out)["errors"], 0);
}

#[test]
fn the_watched_host_hands_the_server_on_and_reads_its_root() {
    let (pipe, wire) = fake(HashMap::new());
    let (mut host, watch) = Watch::host(Box::new(FakeHost::new(&[("a.ts", "x")]).server(pipe)), false);
    assert_eq!(host.read("a.ts").as_deref(), Ok("x"));
    assert!(host.exists("a.ts") && host.env("PATH").is_none() && host.project_file().is_none());
    let mut server = host.spawn(&Request::new("node", ["cli.mjs"])).expect("spawned");
    server.write(&encode(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "rootUri": "file:///home/me/app" } }))).expect("written");
    publish(&wire, "file:///home/me/app/src/a.ts", json!([item(4, 2, "w")]));
    while server.read(1 << 20, 0).is_some_and(|bytes| !bytes.is_empty()) {}
    assert_eq!(watch.panel("s", "b")["problems"][0], json!({ "path": "src/a.ts", "line": 5, "severity": "warning", "message": "w" }));
    assert!(server.drain_stderr().is_empty());
    assert!(!server.ended());
    let now = Instant::now();
    assert!(watch.should_tell(now));
    drop(server);
    assert!(!watch.running(), "a dropped server is no longer running");
    assert!(watch.should_tell(now + Duration::from_millis(1)));
}
