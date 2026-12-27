//! The plugin host over the WebSocket, with the repository's demo plugin, its wasm component run
//! by the real `papote-plugin-runner` in a workspace with a folder: the
//! `workspace/<slug>/plugins` topic, a turn calling the plugin's tool and showing its card, and
//! the `plugin.*` methods. The demo is built first (`pnpm install` then `pnpm build:plugins` at
//! the repository root), the runner by cargo (`common::sandbox`). With the host's `teller`
//! fixture (Node on the PATH): requests on a connection run concurrently, and a backend's
//! `view.event` reaches the plugins topic's watchers.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn demo_catalog() -> Catalog {
    let (catalog, warnings) = Catalog::load(&[repo_plugins()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

#[tokio::test]
async fn the_demo_plugin_over_the_socket() {
    // A fresh app data folder: the demo keeps its roll count there.
    let tmp = tempfile::tempdir().unwrap();
    let work = tmp.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    let sandbox = sandbox(&tmp.path().join("app"));
    let (port, provider) = start_sandboxed(demo_catalog(), sandbox).await;
    let mut c = Client::connect(port).await;
    c.call("hello", json!({ "api": 1 })).await;
    // The demo reads `${workspace}`: without a folder it could not start.
    let folder = json!({ "workspace": "default", "settings": { "folder": work } });
    let set = c.call("settings.set", folder).await;
    assert!(set.get("error").is_none(), "{set}");

    // The topic: the plugin, its tab, its status item and its card view.
    let topic = "workspace/default/plugins";
    let sub = c.call("sub", json!({ "topic": topic })).await;
    let mut seq = sub["result"]["seq"].as_u64().unwrap();
    let demo = &sub["result"]["snapshot"]["plugins"]["demo"];
    assert_eq!(demo["name"], "Demo");
    assert_eq!(demo["unusableHere"], json!([]), "{demo}");
    assert_eq!(
        demo["tabs"][0],
        json!({ "id": "dice", "title": "Dice", "icon": "dices", "view": "dist/views/tab.js" })
    );
    assert_eq!(demo["status"][0]["id"], "rolls");
    assert_eq!(demo["status"][0]["side"], "right");
    assert_eq!(demo["status"][0]["value"], Value::Null);
    assert_eq!(
        demo["cards"][0],
        json!({ "kind": "dice", "view": "dist/cards/dice.js" })
    );
    assert!(
        c.call("sub", json!({ "topic": "workspace/nope/plugins" }))
            .await["error"]["code"]
            == -32001
    );

    // Watching the topic starts the plugin; its status item gets a value. Its first start
    // compiles the component with the debug runner, beside two other plugins: 5 to 7 s with
    // nothing sent meanwhile, more than `recv`'s 5 s.
    let first_value = |op: &Value| op["path"] == json!(["plugins", "demo", "status", 0, "value"]);
    c.wait = Duration::from_secs(30);
    let seen = c.patches_until(topic, &mut seq, first_value).await;
    c.wait = Duration::from_secs(5);
    let mut states: Vec<&Value> = seen
        .iter()
        .flat_map(|p| p["ops"].as_array().unwrap())
        .filter(|op| op["path"] == json!(["plugins", "demo", "state"]))
        .map(|op| &op["value"])
        .collect();
    // A wasm plugin shows `starting` while its component compiles, and again as it launches.
    states.dedup();
    assert_eq!(states, [&json!("starting"), &json!("running")]);
    let last = seen.last().unwrap()["ops"][0]["value"].clone();
    assert_eq!(last["text"], "0 rolls");
    assert_eq!(last["icon"], "dices");

    // A view's module.
    let view = c
        .call(
            "plugin.view",
            json!({ "workspace": "default", "plugin": "demo", "path": "dist/views/tab.js" }),
        )
        .await;
    assert!(
        view["result"]["source"]
            .as_str()
            .unwrap()
            .contains("ui-button")
    );
    let hidden = c
        .call(
            "plugin.view",
            json!({ "workspace": "default", "plugin": "demo", "path": "scripts/build-backend.mjs" }),
        )
        .await;
    assert_eq!(hidden["error"]["code"], -32001);

    // A turn calls the tool; its card arrives on the conversation.
    provider.push_tool_call("toolu_1", "demo__roll_dice", json!({ "count": 2 }));
    provider.push_text("You rolled.");
    let created = c
        .call("conversation.create", json!({ "workspace": "default" }))
        .await;
    let id = created["result"]["conversation"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // Only most important, the default, skips the first use's card: a level that asks.
    let choice = json!({ "conversation": id, "choice": { "approvalMode": "ask-large" } });
    c.call("conversation.choose", choice).await;
    let conv_topic = format!("conversation/{id}");
    let conv = c.call("sub", json!({ "topic": conv_topic })).await;
    let mut conv_seq = conv["result"]["seq"].as_u64().unwrap();
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Roll two dice." }),
    )
    .await;
    // The tool's first use in this workspace waits on the gate: the plugin did not mark it,
    // the person decides. **Always allow** runs it and records it in the grant.
    let is_card = |op: &Value| op["path"][0] == "cards";
    let patches = c.patches_until(&conv_topic, &mut conv_seq, is_card).await;
    let gate = patches
        .iter()
        .flat_map(|p| p["ops"].as_array().unwrap())
        .find(|op| is_card(op))
        .unwrap()["value"]
        .clone();
    assert_eq!(gate["kind"], "confirmation", "{gate}");
    assert_eq!(gate["data"]["why"], "first-use");
    assert_eq!(gate["data"]["firstUse"], true);
    assert_eq!(gate["data"]["tool"], "demo.roll_dice");
    let always = json!({ "card": gate["id"], "answer": { "kind": "confirmation",
        "choice": "always-allow" } });
    let answered = c.call("card.answer", always).await;
    assert!(answered["result"]["resumed"].is_string(), "{answered}");
    let is_dice = |op: &Value| op["path"][0] == "cards" && op["value"]["kind"] == "dice";
    let patches = c.patches_until(&conv_topic, &mut conv_seq, is_dice).await;
    let card = patches
        .iter()
        .flat_map(|p| p["ops"].as_array().unwrap())
        .find(|op| is_dice(op))
        .unwrap()["value"]
        .clone();
    assert_eq!(card["owner"], "demo");
    assert_eq!(card["kind"], "dice");
    assert_eq!(card["status"], Value::Null);
    assert_eq!(card["toolCallId"], "toolu_1");
    assert_eq!(card["data"]["rolls"].as_array().unwrap().len(), 2);
    assert!(card["fallback"].as_str().unwrap().starts_with("Dice 2d6:"));
    let tools: Vec<String> = provider.requests()[0]
        .tools
        .iter()
        .map(|t| t.name.clone())
        .collect();
    for tool in ["demo__roll_dice", "demo__probe_sandbox"] {
        assert!(tools.contains(&tool.to_owned()), "{tools:?}");
    }
    // The roll told the plugin's views, through the plugins topic this client watches.
    // Other events of the plugin (its `contributions` at start) may come first under load.
    let event = loop {
        let event = c.notification("plugin.event").await;
        if event["params"]["name"] == "rolled" {
            break event;
        }
    };
    assert!(event.get("id").is_none());
    let told = &event["params"];
    assert_eq!(told["name"], "rolled");
    assert_eq!(told["plugin"], "demo");
    assert_eq!(told["workspace"], "default");
    assert_eq!(told["data"]["count"], 1);
    assert_eq!(told["data"]["recent"].as_array().unwrap().len(), 1);

    // The plugin's handlers.
    let call = |handler: &str, args: Value| json!({ "workspace": "default", "plugin": "demo", "handler": handler, "args": args });
    let rolled = c
        .call("plugin.call", call("roll", json!({ "count": 3 })))
        .await;
    assert_eq!(
        rolled["result"]["value"]["rolls"].as_array().unwrap().len(),
        3
    );
    let refreshed = c
        .call(
            "plugin.refreshStatus",
            json!({ "workspace": "default", "plugin": "demo", "id": "rolls" }),
        )
        .await;
    assert_eq!(refreshed["result"]["value"]["text"], "2 rolls");
    let refused = c
        .call("plugin.call", call("roll", json!({ "sides": 1 })))
        .await;
    assert_eq!(refused["error"]["code"], -32006);
    assert_eq!(refused["error"]["data"]["code"], -32602);
    // The view the shell names: one the manifest declares runs, a forged or malformed one is
    // refused (Browser plugin, decision 16).
    let from = |view: &str| {
        let mut params = call("roll", json!({ "count": 1 }));
        params["view"] = json!(view);
        params
    };
    let tab = c.call("plugin.call", from("shell.tab:dice")).await;
    assert!(tab["result"]["value"]["rolls"].is_array(), "{tab}");
    for view in ["shell.tab:forged", "dice"] {
        let forged = c.call("plugin.call", from(view)).await;
        assert_eq!(forged["error"]["code"], -32602, "{view}: {forged}");
    }
    let protocol = c.call("plugin.call", call("initialize", json!({}))).await;
    assert_eq!(protocol["error"]["code"], -32602);
    let missing = c
        .call(
            "plugin.call",
            json!({ "workspace": "default", "plugin": "nope", "handler": "x" }),
        )
        .await;
    assert_eq!(missing["error"]["code"], -32001);
    let restarted = c
        .call(
            "plugin.restart",
            json!({ "workspace": "default", "plugin": "demo" }),
        )
        .await;
    assert_eq!(restarted["result"], json!({}));
}

/// The host crate's fixture plugin `teller`: a `sleep` handler, and `tell`, which sends
/// `view.event` `{ name, data }` before answering.
fn teller_catalog() -> Catalog {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../papote-plugin-host/tests/fixtures/events");
    let (catalog, warnings) = Catalog::load(&[dir]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

fn teller(handler: &str, args: Value) -> Value {
    json!({ "workspace": "default", "plugin": "teller", "handler": handler, "args": args })
}

#[tokio::test]
async fn a_slow_request_does_not_hold_up_the_next() {
    let (port, _provider) = start_with(teller_catalog()).await;
    let mut c = Client::connect(port).await;
    c.call("hello", json!({ "api": 1 })).await;
    let created = c
        .call("conversation.create", json!({ "workspace": "default" }))
        .await;
    let conv = created["result"]["conversation"]["id"].clone();
    // Started now, so the slow call below takes the handler's own time.
    let warm = c
        .call("plugin.call", teller("sleep", json!({ "ms": 1 })))
        .await;
    assert_eq!(warm["result"]["value"]["slept"], 1);

    let started = Instant::now();
    let slow = c
        .send("plugin.call", teller("sleep", json!({ "ms": 3000 })))
        .await;
    let list = c.send("workspace.list", json!({})).await;
    let stop = c
        .send("conversation.stop", json!({ "conversation": conv }))
        .await;

    let listed = c.reply(list).await;
    assert_eq!(listed["result"]["workspaces"][0]["slug"], "default");
    let stopped = c.reply(stop).await;
    assert_eq!(stopped["result"], json!({ "stopped": null }));
    let quick = started.elapsed();
    assert!(quick < Duration::from_millis(1500), "{quick:?}");
    assert!(
        !c.notes.iter().any(|m| m["id"] == slow),
        "the slow call answered before the quick ones"
    );

    let slept = c.reply(slow).await;
    assert_eq!(slept["result"]["value"]["slept"], 3000);
    assert!(started.elapsed() >= Duration::from_millis(3000));
}

#[tokio::test]
async fn a_view_event_reaches_the_watchers_of_the_plugins_topic_only() {
    let (port, _provider) = start_with(teller_catalog()).await;
    let mut watcher = Client::connect(port).await;
    watcher.call("hello", json!({ "api": 1 })).await;
    let sub = watcher
        .call("sub", json!({ "topic": "workspace/default/plugins" }))
        .await;
    assert_eq!(
        sub["result"]["snapshot"]["plugins"]["teller"]["state"],
        "idle"
    );

    // Another connection, watching only the workspace, makes the backend tell its views.
    let mut caller = Client::connect(port).await;
    caller.call("hello", json!({ "api": 1 })).await;
    caller
        .call("sub", json!({ "topic": "workspace/default" }))
        .await;
    let data = json!({ "total": 8, "rolls": [3, 5] });
    let told = caller
        .call(
            "plugin.call",
            teller("tell", json!({ "name": "rolled", "data": data })),
        )
        .await;
    assert_eq!(told["result"]["value"], json!({}));

    let event = watcher.notification("plugin.event").await;
    assert_eq!(
        event["params"],
        json!({ "workspace": "default", "plugin": "teller", "name": "rolled", "data": data })
    );
    assert!(event.get("id").is_none());
    // Not a patch: the topic's patches keep their own `seq` (the start's state changes).
    let mut seq = sub["result"]["seq"].as_u64().unwrap();
    let running = |op: &Value| op["value"] == "running";
    watcher
        .patches_until("workspace/default/plugins", &mut seq, running)
        .await;

    // The caller does not watch the plugins topic: it got nothing. Its outbox is in order, so
    // a reply sent after the event would follow it.
    caller.call("workspace.list", json!({})).await;
    assert!(
        !caller.notes.iter().any(|m| m["method"] == "plugin.event"),
        "{:?}",
        caller.notes
    );

    // Once the watcher leaves the topic, the events stop reaching it.
    watcher
        .call("unsub", json!({ "topic": "workspace/default/plugins" }))
        .await;
    caller
        .call("plugin.call", teller("tell", json!({ "name": "again" })))
        .await;
    watcher.call("workspace.list", json!({})).await;
    assert!(
        !watcher
            .notes
            .iter()
            .any(|m| m["method"] == "plugin.event" && m["params"]["name"] == "again"),
        "{:?}",
        watcher.notes
    );
}
