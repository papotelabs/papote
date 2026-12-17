//! The server end to end on 127.0.0.1: handshake checks, `hello`, `sub` snapshots and `seq`'d
//! patches, a turn with a question card, over real SQLite (in memory) and a scripted provider.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::{Value, json};

#[tokio::test]
async fn the_handshake_checks_token_origin_and_host() {
    let (port, _) = start().await;
    let wrong = TOKEN.replace('0', "f");
    assert_eq!(status(open(port, None, ORIGIN, &wrong).await), 401);
    assert_eq!(
        status(open(port, None, "https://evil.example", TOKEN).await),
        403
    );
    let host = format!("localhost:{port}");
    assert_eq!(status(open(port, Some(&host), ORIGIN, TOKEN).await), 403);
    assert!(open(port, None, ORIGIN, TOKEN).await.is_ok());
}

#[tokio::test]
async fn hello_comes_first_and_checks_the_api() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    assert_eq!(
        c.call("workspace.list", json!({})).await["error"]["code"],
        -32004
    );
    let wrong = c.call("hello", json!({ "api": 99 })).await;
    assert_eq!(wrong["error"]["code"], -32004);
    assert_eq!(wrong["error"]["data"]["api"], 1);
    let ok = c.call("hello", json!({ "api": 1 })).await;
    assert_eq!(ok["result"]["api"], 1);
    // The machine's name, read from the OS; the mismatch's `data` carries it too.
    let host = ok["result"]["host"].as_str().unwrap_or_default();
    assert!(!host.is_empty(), "{ok}");
    assert_eq!(wrong["error"]["data"]["host"], ok["result"]["host"]);
    assert_eq!(
        c.call("nope.nothing", json!({})).await["error"]["code"],
        -32601
    );
    // `unsub` is one method, not a namespace.
    let unsub_more = c
        .call("unsub.anything", json!({ "topic": "workspaces" }))
        .await;
    assert_eq!(unsub_more["error"]["code"], -32601, "{unsub_more}");
    assert_eq!(
        c.call("sub", json!({ "topic": "files/x" })).await["error"]["code"],
        -32602
    );
}

#[tokio::test]
async fn a_turn_streams_asks_and_resumes_over_the_socket() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.call("hello", json!({ "api": 1 })).await;
    let list = c.call("workspace.list", json!({})).await;
    assert_eq!(list["result"]["workspaces"][0]["slug"], "default");

    let ws = c.call("sub", json!({ "topic": "workspace/default" })).await;
    assert_eq!(ws["result"]["seq"], 0);
    assert_eq!(
        ws["result"]["snapshot"]["workspace"]["settings"]["maxStepsPerTurn"], 0,
        "a new workspace has no step cap"
    );
    let created = c
        .call("conversation.create", json!({ "workspace": "default" }))
        .await;
    let id = created["result"]["conversation"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let p = c.patch().await;
    assert_eq!(
        (p["topic"].as_str(), p["seq"].as_u64()),
        (Some("workspace/default"), Some(1))
    );
    assert_eq!(p["ops"][0]["path"], json!(["conversations", id]));

    let topic = format!("conversation/{id}");
    let snap = c.call("sub", json!({ "topic": topic })).await;
    assert_eq!(snap["result"]["seq"], 0);
    assert_eq!(
        snap["result"]["snapshot"]["conversation"]["state"],
        "your-turn"
    );

    provider.push_tool_call("toolu_1", "papote__ask", json!({ "questions": [ {
        "question": "Which database?", "header": "Database",
        "options": [ { "label": "SQLite", "description": "One file" }, { "label": "Postgres", "description": "A server" } ] } ] }));
    provider.push_text("Done.");
    let sent = c
        .call(
            "conversation.send",
            json!({ "conversation": id, "text": "Pick a database" }),
        )
        .await;
    assert!(sent["result"]["turn"].as_str().unwrap().starts_with("r_"));

    let mut seq = 0;
    let is_card = |op: &Value| op["path"][0] == "cards";
    let before = c.patches_until(&topic, &mut seq, is_card).await;
    let card_op = before.last().unwrap()["ops"]
        .as_array()
        .unwrap()
        .iter()
        .find(|op| is_card(op))
        .unwrap()
        .clone();
    assert_eq!(card_op["value"]["kind"], "question");
    assert_eq!(card_op["value"]["status"], "pending");
    let card_id = card_op["value"]["id"].as_str().unwrap().to_owned();

    let answer = json!({ "card": card_id, "answer": { "kind": "question",
        "answers": [ { "index": 0, "selected": ["SQLite"] } ] } });
    let answered = c.call("card.answer", answer.clone()).await;
    assert!(
        answered["result"]["resumed"].as_str().is_some(),
        "{answered}"
    );

    let ends =
        |op: &Value| op["path"] == json!(["conversation"]) && op["value"]["state"] == "your-turn";
    let after = c.patches_until(&topic, &mut seq, ends).await;
    assert_eq!(
        appended(&after),
        "ne.",
        "the second chunk streams as an append"
    );
    let again = c.call("card.answer", answer).await;
    assert_eq!(again["error"]["code"], -32002, "a card is answered once");

    // A fresh `sub` (as after a gap) returns the current state at the current seq.
    let fresh = c.call("sub", json!({ "topic": topic })).await["result"].clone();
    assert_eq!(fresh["seq"], seq);
    let messages: Vec<Value> = fresh["snapshot"]["messages"]
        .as_object()
        .unwrap()
        .values()
        .cloned()
        .collect();
    assert_eq!(messages.len(), 4, "user, ask call, its result, answer");
    assert_eq!(messages[3]["blocks"][0]["text"], "Done.");
    assert_eq!(messages[3]["status"], "complete");
    let card = &fresh["snapshot"]["cards"][&card_id];
    assert_eq!(card["status"], "answered");
    assert_eq!(card["outcome"]["answers"][0]["selected"][0], "SQLite");
    let request = provider.requests().pop().unwrap();
    assert!(format!("{:?}", request.messages.last().unwrap().blocks).contains("Database: SQLite"));

    assert_eq!(
        c.call("unsub", json!({ "topic": topic })).await["result"],
        json!({})
    );
}

#[tokio::test]
async fn settings_set_patches_the_workspace() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.call("hello", json!({ "api": 1 })).await;
    c.call("sub", json!({ "topic": "workspace/default" })).await;
    let set = c
        .call(
            "settings.set",
            json!({ "workspace": "default", "settings": { "maxCostPerTurn": 2.5 } }),
        )
        .await;
    assert_eq!(set["result"]["maxCostPerTurn"], 2.5);
    assert_eq!(set["result"]["maxStepsPerTurn"], 0);
    let p = c.patch().await;
    assert_eq!(p["ops"][0]["path"], json!(["workspace", "settings"]));
    let bad = c
        .call(
            "settings.set",
            json!({ "workspace": "default", "settings": { "maxCostPerTurn": 0.0000001 } }),
        )
        .await;
    assert_eq!(bad["error"]["code"], -32602);
    // 0: no cap.
    let none = c
        .call(
            "settings.set",
            json!({ "workspace": "default", "settings": { "maxCostPerTurn": 0, "maxStepsPerTurn": 0 } }),
        )
        .await;
    assert_eq!(none["result"]["maxCostPerTurn"], 0.0, "{none}");
    assert_eq!(none["result"]["maxStepsPerTurn"], 0, "{none}");
}

#[tokio::test]
async fn settings_set_sets_checks_and_clears_the_folder() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.call("hello", json!({ "api": 1 })).await;
    let list = c.call("workspace.list", json!({})).await;
    assert!(list["result"]["workspaces"][0]["folder"].is_null());
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_str().unwrap();
    let set = |folder: serde_json::Value| json!({ "workspace": "default", "settings": { "folder": folder } });
    for bad in [
        json!("relative/dir"),
        json!(tmp.path().join("gone")),
        json!(" "),
    ] {
        let r = c.call("settings.set", set(bad.clone())).await;
        assert_eq!(r["error"]["code"], -32602, "{bad}: {r}");
    }
    let r = c.call("settings.set", set(json!(dir))).await;
    assert_eq!(
        r["result"]["maxStepsPerTurn"], 0,
        "the result is still the settings"
    );
    let list = c.call("workspace.list", json!({})).await;
    assert_eq!(list["result"]["workspaces"][0]["folder"], dir);
    c.call("settings.set", set(json!(null))).await;
    let list = c.call("workspace.list", json!({})).await;
    assert!(list["result"]["workspaces"][0]["folder"].is_null());
}

#[tokio::test]
async fn conversation_stop_ends_a_streaming_turn() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.call("hello", json!({ "api": 1 })).await;
    let created = c
        .call("conversation.create", json!({ "workspace": "default" }))
        .await;
    let id = created["result"]["conversation"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let topic = format!("conversation/{id}");
    c.call("sub", json!({ "topic": topic })).await;

    provider.push(papote_core::fakes::Script::Hang(vec![Ok(
        papote_core::provider::ProviderEvent::TextDelta("Half an ans".into()),
    )]));
    let sent = c
        .call(
            "conversation.send",
            json!({ "conversation": id, "text": "Go" }),
        )
        .await;
    let turn = sent["result"]["turn"].clone();
    let mut seq = 0;
    let streams = |op: &Value| op["value"]["text"] == "Half an ans";
    c.patches_until(&topic, &mut seq, streams).await;

    let stopped = c
        .call("conversation.stop", json!({ "conversation": id }))
        .await;
    assert_eq!(stopped["result"], json!({ "stopped": turn }), "{stopped}");
    let ends =
        |op: &Value| op["path"] == json!(["conversation"]) && op["value"]["state"] == "your-turn";
    let after = c.patches_until(&topic, &mut seq, ends).await;
    let marked = after
        .iter()
        .flat_map(|p| p["ops"].as_array().unwrap().clone())
        .any(|op| op["path"][0] == "messages" && op["value"]["status"] == "stopped");
    assert!(marked, "the stopped message is patched: {after:?}");

    let again = c
        .call("conversation.stop", json!({ "conversation": id }))
        .await;
    assert_eq!(again["result"], json!({ "stopped": null }));
    let unknown = c
        .call(
            "conversation.stop",
            json!({ "conversation": "c_01J00000000000000000000000" }),
        )
        .await;
    assert_eq!(unknown["error"]["code"], -32001);

    provider.push_text("Fine.");
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Again" }),
    )
    .await;
    let done = c.patches_until(&topic, &mut seq, ends).await;
    assert_eq!(appended(&done), "ne.");
    let request = provider.requests().pop().unwrap();
    assert!(!format!("{:?}", request.messages).contains("Half an ans"));
}

/// A reconnect, or a second window, during a long answer: the first `sub` to the conversation
/// arrives mid-stream. Its snapshot holds the text streamed so far (the store saves the
/// message empty until it ends), and the patches that follow apply to it.
#[tokio::test]
async fn a_first_sub_mid_stream_gets_the_text_streamed_so_far() {
    let (port, provider) = start().await;
    let mut sender = Client::connect(port).await;
    sender.hello().await;
    let id = sender.create().await;
    let topic = format!("conversation/{id}");
    provider.push(papote_core::fakes::Script::Hang(vec![
        Ok(papote_core::provider::ProviderEvent::TextDelta(
            "Half ".into(),
        )),
        Ok(papote_core::provider::ProviderEvent::TextDelta(
            "an ans".into(),
        )),
    ]));
    // Nobody watches the conversation while it streams.
    let sent = sender
        .call(
            "conversation.send",
            json!({ "conversation": id, "text": "Go" }),
        )
        .await;
    assert!(sent["result"]["turn"].is_string(), "{sent}");

    // Time for the turn to stream both chunks and wait on the provider.
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let mut late = Client::connect(port).await;
    late.hello().await;
    let streamed = |snapshot: &Value| {
        snapshot["messages"]
            .as_object()
            .into_iter()
            .flat_map(|m| m.values())
            .find(|m| m["status"] == "streaming")
            .map(|m| m["blocks"][0]["text"].clone())
    };
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    let seq = loop {
        let sub = late.call("sub", json!({ "topic": topic })).await;
        assert!(sub["error"].is_null(), "the snapshot loads: {sub}");
        let result = &sub["result"];
        if streamed(&result["snapshot"]) == Some(json!("Half an ans")) {
            break result["seq"].as_u64().unwrap();
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the streamed text never reached a first sub: {result}"
        );
        late.call("unsub", json!({ "topic": topic })).await;
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    };

    // What follows applies to that snapshot: the stop sets the message stopped, and a
    // second `sub` (the server's own copy) still loads.
    let stopped = sender
        .call("conversation.stop", json!({ "conversation": id }))
        .await;
    assert!(stopped["result"]["stopped"].is_string(), "{stopped}");
    let mut seq = seq;
    let ends = |op: &Value| sets_state(op, "your-turn");
    late.patches_until(&topic, &mut seq, ends).await;
    let again = sender.call("sub", json!({ "topic": topic })).await;
    let messages = again["result"]["snapshot"]["messages"].as_object().unwrap();
    assert!(
        messages.values().all(|m| m["status"] != "streaming"),
        "{again}"
    );
}
