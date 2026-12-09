//! Misbehaving plugins seen through the WebSocket (Node on the PATH), with the host crate's
//! fixtures: each fault reaches the shell as the error code the wiki names (Backend design, As
//! built in the MVP: the methods: -32005 with its reason, -32006, -32602), and a turn whose tool
//! crashes, never answers or does not exist ends cleanly (Stopping a turn; Plugin runtime).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use serde_json::{Value, json};
use std::path::PathBuf;

fn fixtures(rel: &str) -> Catalog {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../papote-plugin-host/tests/fixtures")
        .join(rel);
    let (catalog, warnings) = Catalog::load(&[dir]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

fn call(plugin: &str, handler: &str, args: Value) -> Value {
    json!({ "workspace": "default", "plugin": plugin, "handler": handler, "args": args })
}

#[tokio::test]
async fn plugin_faults_reach_the_shell_as_their_codes() {
    let (port, _) = start_with(fixtures("hostile/rogue")).await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    let ok = c
        .call(
            "plugin.call",
            call("rogue", "echo", json!({ "a": [1, "é"] })),
        )
        .await;
    assert_eq!(ok["result"]["value"], json!({ "a": [1, "é"] }), "{ok}");
    let none = c
        .call("plugin.call", call("rogue", "no_result", json!({})))
        .await;
    assert_eq!(none["error"]["code"], -32005, "{none}");
    assert_eq!(none["error"]["data"]["reason"], "protocol");
    let missing = c
        .call("plugin.call", call("rogue", "nothing_here", json!({})))
        .await;
    assert_eq!(missing["error"]["code"], -32006, "{missing}");
    assert_eq!(missing["error"]["data"]["code"], -32601);
    for handler in [
        "initialize",
        "ping",
        "tools/call",
        "notifications/cancelled",
        "",
        "a b",
    ] {
        let refused = c
            .call("plugin.call", call("rogue", handler, json!({})))
            .await;
        assert_eq!(refused["error"]["code"], -32602, "{handler:?}: {refused}");
    }
    for args in [json!([1]), json!("x"), json!(1)] {
        let refused = c
            .call("plugin.call", call("rogue", "echo", args.clone()))
            .await;
        assert_eq!(refused["error"]["code"], -32602, "{args}: {refused}");
    }
    for path in [
        "../hostile/rogue/rogue/main.mjs",
        "main.mjs",
        "plugin.json",
        "C:/x.js",
    ] {
        let view = c
            .call(
                "plugin.view",
                json!({ "workspace": "default", "plugin": "rogue", "path": path }),
            )
            .await;
        let code = view["error"]["code"].as_i64();
        assert!(matches!(code, Some(-32602 | -32001)), "{path}: {view}");
    }

    // A line that is not JSON fails the plugin: -32005 now and after, until a restart.
    let garbled = c
        .call("plugin.call", call("rogue", "garble", json!({})))
        .await;
    assert_eq!(garbled["error"]["code"], -32005, "{garbled}");
    let after = c
        .call("plugin.call", call("rogue", "echo", json!({})))
        .await;
    assert_eq!(after["error"]["code"], -32005);
    assert_eq!(after["error"]["data"]["reason"], "unavailable");
    let restarted = c
        .call(
            "plugin.restart",
            json!({ "workspace": "default", "plugin": "rogue" }),
        )
        .await;
    assert_eq!(restarted["result"], json!({}));
    let back = c
        .call("plugin.call", call("rogue", "echo", json!({ "b": 1 })))
        .await;
    assert_eq!(back["result"]["value"], json!({ "b": 1 }));
}

/// Lifts the conversation's gates (approval mode **Never**): these tests are about hostile
/// plugins, not the first-use card a plugin tool waits on otherwise.
async fn never_asks(c: &mut Client, conv: &str) {
    let chosen = c
        .call(
            "conversation.choose",
            json!({ "conversation": conv, "choice": { "approvalMode": "never" } }),
        )
        .await;
    assert_eq!(
        chosen["result"]["conversation"]["approvalMode"], "never",
        "{chosen}"
    );
}

#[tokio::test]
async fn a_turn_survives_bad_tool_names_and_a_crashing_tool() {
    let (port, provider) = start_with(fixtures("")).await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let conv = c.create().await;
    never_asks(&mut c, &conv).await;
    let topic = format!("conversation/{conv}");
    c.call("sub", json!({ "topic": topic })).await;

    // The model names tools that do not exist or are malformed, then one that crashes.
    for (i, name) in [
        "rogue__",
        "__x",
        "nope__tool",
        "papote__nope",
        "crashy__crash__x",
        "crashy__crash",
    ]
    .into_iter()
    .enumerate()
    {
        provider.push_tool_call(&format!("toolu_{i}"), name, json!({}));
    }
    provider.push_tool_call("toolu_ask", "papote__ask", json!({ "questions": [] }));
    provider.push_text("Gave up.");
    c.call(
        "conversation.send",
        json!({ "conversation": conv, "text": "Try tools." }),
    )
    .await;
    let mut seq = 0;
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;

    let snap = c.resub(&topic).await;
    let messages: Vec<Value> = snap["snapshot"]["messages"]
        .as_object()
        .unwrap()
        .values()
        .cloned()
        .collect();
    let results: Vec<&Value> = messages
        .iter()
        .flat_map(|m| m["blocks"].as_array().unwrap())
        .filter(|b| b["type"] == "toolResult" || b.get("toolCallId").is_some())
        .collect();
    assert_eq!(results.len(), 7, "every call got a result: {results:?}");
    assert!(results.iter().all(|r| r["isError"] == true), "{results:?}");
    let last = messages
        .iter()
        .max_by_key(|m| m["id"].as_str().unwrap().to_owned())
        .unwrap();
    assert_eq!(last["blocks"][0]["text"], "Gave up.");
    // The crash shows on the plugins topic; the turn did not wait for it to be restarted.
    let plugins = c.resub("workspace/default/plugins").await;
    let crashy = &plugins["snapshot"]["plugins"]["crashy"];
    assert_eq!(crashy["state"], "failed", "{crashy}");
    assert!(
        crashy["error"].as_str().unwrap().contains("about to crash"),
        "{crashy}"
    );
}

#[tokio::test]
async fn stop_cuts_a_tool_that_never_answers() {
    let (port, provider) = start_with(fixtures("events")).await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let conv = c.create().await;
    never_asks(&mut c, &conv).await;
    let topic = format!("conversation/{conv}");
    c.call("sub", json!({ "topic": topic })).await;
    provider.push_tool_call("toolu_w", "teller__wait", json!({}));
    let sent = c
        .call(
            "conversation.send",
            json!({ "conversation": conv, "text": "Wait." }),
        )
        .await;
    let turn = sent["result"]["turn"].clone();
    // The call is made once the assistant message holding it is saved.
    let mut seq = 0;
    c.patches_until(&topic, &mut seq, |op| {
        op["value"]["blocks"]
            .as_array()
            .is_some_and(|b| b.iter().any(|x| x["name"] == "teller.wait"))
    })
    .await;
    let stopped = c
        .call("conversation.stop", json!({ "conversation": conv }))
        .await;
    assert_eq!(stopped["result"], json!({ "stopped": turn }), "{stopped}");
    let snap = c.resub(&topic).await;
    assert_eq!(snap["snapshot"]["conversation"]["state"], "your-turn");
    let text = snap["snapshot"]["messages"].to_string();
    assert!(text.contains(papote_core::history::STOPPED), "{text}");
    // The plugin still runs: a handler answers.
    let slept = c
        .call("plugin.call", call("teller", "sleep", json!({ "ms": 1 })))
        .await;
    assert_eq!(slept["result"]["value"]["slept"], 1, "{slept}");
}

/// Wiki row 112 over the socket: a broken folder named `demo` beside a valid plugin whose id
/// is `demo`. The topic lists the valid one under `demo` and the broken one under
/// `folder:demo` with its error; `demo` reaches the valid one, `folder:demo` reaches nothing.
#[tokio::test]
async fn a_refused_folder_is_listed_as_folder_and_its_name_and_takes_no_call() {
    let root = std::env::temp_dir().join(format!("papote-ws-shadow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let put = |folder: &str, manifest: &str| {
        let dir = root.join(folder);
        std::fs::create_dir_all(dir.join("views")).unwrap();
        std::fs::write(dir.join("plugin.json"), manifest).unwrap();
        std::fs::write(dir.join("views/tab.js"), format!("// {folder}")).unwrap();
    };
    put("demo", "{ broken");
    let valid = json!({
        "id": "demo", "name": "Demo", "version": "1.0.0", "api": 1,
        "contribute": { "shell.tab": [{ "id": "main", "title": "Main", "icon": "box", "view": "views/tab.js" }] }
    });
    put("zz-real-demo", &valid.to_string());
    let (catalog, warnings) = Catalog::load(std::slice::from_ref(&root));
    assert!(warnings.is_empty(), "{warnings:?}");
    let (port, _) = start_with(catalog).await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    let sub = c.resub("workspace/default/plugins").await;
    let plugins = sub["snapshot"]["plugins"].as_object().unwrap();
    let keys: Vec<&str> = plugins.keys().map(String::as_str).collect();
    assert_eq!(keys, ["demo", "folder:demo"], "{sub}");
    assert_eq!(plugins["demo"]["name"], "Demo");
    assert_eq!(plugins["demo"]["error"], Value::Null);
    assert_eq!(plugins["folder:demo"]["id"], "folder:demo");
    assert_eq!(plugins["folder:demo"]["name"], "demo");
    assert_eq!(plugins["folder:demo"]["state"], "failed");
    assert!(plugins["folder:demo"]["error"].is_string());

    let view =
        |plugin: &str| json!({ "workspace": "default", "plugin": plugin, "path": "views/tab.js" });
    let real = c.call("plugin.view", view("demo")).await;
    assert_eq!(real["result"]["source"], "// zz-real-demo", "{real}");
    let broken = c.call("plugin.view", view("folder:demo")).await;
    assert_eq!(broken["error"]["code"], -32005, "{broken}");
    assert_eq!(broken["error"]["data"]["reason"], "unavailable");
    let called = c
        .call("plugin.call", call("folder:demo", "echo", json!({})))
        .await;
    assert_eq!(called["error"]["code"], -32005, "{called}");
    assert_eq!(called["error"]["data"]["reason"], "unavailable");
    let restarted = c
        .call(
            "plugin.restart",
            json!({ "workspace": "default", "plugin": "folder:demo" }),
        )
        .await;
    assert_eq!(restarted["error"]["code"], -32005, "{restarted}");
    let _ = std::fs::remove_dir_all(&root);
}
