//! Turns under stress, end to end over the WebSocket: the client that started a turn vanishes,
//! two clients share a conversation, Stop races the end of a turn, and the sidecar restarts
//! mid-turn and the person resumes (wiki: Backend design, As built in the MVP: the methods and
//! Stopping a turn; Agent protocol, When the backend restarts).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use papote_core::fakes::Script;
use papote_core::provider::ProviderEvent;
use papote_plugin_host::Catalog;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::sync::Arc;

fn hang(text: &str) -> Script {
    Script::Hang(vec![Ok(ProviderEvent::TextDelta(text.into()))])
}

fn streams(text: &'static str) -> impl Fn(&Value) -> bool {
    move |op: &Value| op["text"] == text || op["value"]["text"] == text
}

/// Messages of a snapshot, oldest first.
fn messages(snapshot: &Value) -> Vec<Value> {
    let mut list: Vec<Value> = snapshot["messages"]
        .as_object()
        .unwrap()
        .values()
        .cloned()
        .collect();
    list.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    list
}

#[tokio::test]
async fn a_turn_goes_on_when_its_client_vanishes_and_another_stops_it() {
    let (port, provider) = start().await;
    let mut a = Client::connect(port).await;
    a.hello().await;
    let conv = a.create().await;
    let topic = format!("conversation/{conv}");
    a.call("sub", json!({ "topic": topic })).await;
    provider.push(hang("Half an ans"));
    let sent = a
        .call(
            "conversation.send",
            json!({ "conversation": conv, "text": "Go" }),
        )
        .await;
    let turn = sent["result"]["turn"].clone();
    let mut seq = 0;
    a.patches_until(&topic, &mut seq, streams("Half an ans"))
        .await;
    // Gone without a close frame, as a killed webview.
    drop(a);

    let mut b = Client::connect(port).await;
    b.hello().await;
    let snap = b.resub(&topic).await;
    assert_eq!(
        snap["snapshot"]["conversation"]["state"], "working",
        "{snap}"
    );
    // A send while the turn runs waits in it, queued; B takes it back.
    let queued = b
        .call(
            "conversation.send",
            json!({ "conversation": conv, "text": "Me too" }),
        )
        .await;
    let message = queued["result"]["queued"].clone();
    assert!(message.is_string(), "{queued}");
    assert!(queued["result"].get("turn").is_none(), "{queued}");
    let taken = b
        .call(
            "conversation.unqueue",
            json!({ "conversation": conv, "message": message }),
        )
        .await;
    assert_eq!(taken["result"], Value::Null, "{taken}");
    let again = b
        .call(
            "conversation.unqueue",
            json!({ "conversation": conv, "message": message }),
        )
        .await;
    assert_eq!(again["error"]["code"], -32002, "{again}");

    let stopped = b
        .call("conversation.stop", json!({ "conversation": conv }))
        .await;
    assert_eq!(stopped["result"], json!({ "stopped": turn }), "{stopped}");
    let snap = b.resub(&topic).await;
    assert_eq!(snap["snapshot"]["conversation"]["state"], "your-turn");
    let list = messages(&snap["snapshot"]);
    assert!(
        !format!("{list:?}").contains("Half an ans"),
        "partial text dropped: {list:?}"
    );
    assert!(
        !format!("{list:?}").contains("Me too"),
        "taken back: {list:?}"
    );
    assert!(list.iter().all(|m| m["status"] != "streaming"), "{list:?}");
}

#[tokio::test]
async fn two_clients_on_one_conversation_see_the_same_patches() {
    let (port, provider) = start().await;
    let mut a = Client::connect(port).await;
    let mut b = Client::connect(port).await;
    a.hello().await;
    b.hello().await;
    let conv = a.create().await;
    let topic = format!("conversation/{conv}");
    let sa = a.call("sub", json!({ "topic": topic })).await["result"]["seq"].clone();
    let sb = b.call("sub", json!({ "topic": topic })).await["result"]["seq"].clone();
    assert_eq!(sa, sb);

    provider.push(hang("Thinking"));
    a.call(
        "conversation.send",
        json!({ "conversation": conv, "text": "Hi" }),
    )
    .await;
    let (mut seq_a, mut seq_b) = (sa.as_u64().unwrap(), sb.as_u64().unwrap());
    a.patches_until(&topic, &mut seq_a, streams("Thinking"))
        .await;
    b.patches_until(&topic, &mut seq_b, streams("Thinking"))
        .await;
    // B cannot start a second turn over A's: its message waits in A's turn, until taken back.
    let queued = b
        .call(
            "conversation.send",
            json!({ "conversation": conv, "text": "Hijack" }),
        )
        .await;
    assert!(queued["result"]["queued"].is_string(), "{queued}");
    assert!(queued["result"].get("turn").is_none(), "{queued}");
    let taken = b
        .call(
            "conversation.unqueue",
            json!({ "conversation": conv, "message": queued["result"]["queued"] }),
        )
        .await;
    assert_eq!(taken["result"], Value::Null, "{taken}");
    // Both ask to stop at once: one stops the turn, the other finds nothing (or is told busy).
    let ia = a
        .send("conversation.stop", json!({ "conversation": conv }))
        .await;
    let ib = b
        .send("conversation.stop", json!({ "conversation": conv }))
        .await;
    let (ra, rb) = (a.reply(ia).await, b.reply(ib).await);
    let stopped: Vec<&Value> = [&ra, &rb]
        .into_iter()
        .filter(|r| r["result"]["stopped"].is_string())
        .collect();
    assert_eq!(
        stopped.len(),
        1,
        "exactly one stop ends the turn: {ra} {rb}"
    );
    for r in [&ra, &rb] {
        let ok = r["result"]["stopped"].is_string()
            || r["result"]["stopped"].is_null() && r.get("result").is_some()
            || r["error"]["code"] == -32003;
        assert!(ok, "{r}");
    }

    let pa = a
        .patches_until(&topic, &mut seq_a, |op| sets_state(op, "your-turn"))
        .await;
    let pb = b
        .patches_until(&topic, &mut seq_b, |op| sets_state(op, "your-turn"))
        .await;
    assert_eq!(
        pa, pb,
        "both watchers get the same patches with the same seq"
    );

    // The conversation is free again, for either of them.
    provider.push_text("Fine.");
    let again = b
        .call(
            "conversation.send",
            json!({ "conversation": conv, "text": "Again" }),
        )
        .await;
    assert!(again["result"]["turn"].is_string(), "{again}");
    let pa = a
        .patches_until(&topic, &mut seq_a, |op| sets_state(op, "your-turn"))
        .await;
    let pb = b
        .patches_until(&topic, &mut seq_b, |op| sets_state(op, "your-turn"))
        .await;
    assert_eq!(pa, pb);
    assert_eq!(appended(&pa), "ne.");
}

#[tokio::test]
async fn stop_racing_the_end_of_a_turn_leaves_the_conversation_consistent() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let conv = c.create().await;
    let topic = format!("conversation/{conv}");
    let mut seq = c.resub(&topic).await["seq"].as_u64().unwrap();
    let (mut stopped, mut finished) = (0, 0);
    for round in 0..30 {
        // The last round's `your-turn` is published under a hold (the loop's, or the stop's
        // when it ended a turn no loop drove yet): a send before its release is busy or queued.
        c.wait_until_let_go(&conv).await;
        provider.push_text("Done quickly.");
        let send = c
            .send(
                "conversation.send",
                json!({ "conversation": conv, "text": format!("Round {round}") }),
            )
            .await;
        let stop = c
            .send("conversation.stop", json!({ "conversation": conv }))
            .await;
        let mut sent = c.reply(send).await;
        while sent["error"]["code"] == -32003 {
            // Busy: the server runs both requests at once and the stop got in first, holding
            // the conversation while it found nothing to stop. Retry, as the shell does.
            sent = c
                .call(
                    "conversation.send",
                    json!({ "conversation": conv, "text": format!("Round {round}") }),
                )
                .await;
        }
        let turn = sent["result"]["turn"].clone();
        assert!(turn.is_string(), "round {round}: {sent}");
        let mut answer = c.reply(stop).await;
        while answer["error"]["code"] == -32003 {
            // Busy: the send still held the conversation. Retry, as the shell does.
            answer = c
                .call("conversation.stop", json!({ "conversation": conv }))
                .await;
        }
        match &answer["result"]["stopped"] {
            Value::Null => finished += 1,
            s if *s == turn => stopped += 1,
            other => panic!("round {round}: stopped another turn {other}: {answer}"),
        }
        // Either way the turn ends with the conversation back to the person.
        c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
            .await;
        let snap = c.resub(&topic).await;
        seq = snap["seq"].as_u64().unwrap();
        assert_eq!(
            snap["snapshot"]["conversation"]["state"], "your-turn",
            "round {round}"
        );
        let list = messages(&snap["snapshot"]);
        assert!(
            list.iter().all(|m| m["status"] != "streaming"),
            "round {round}: {list:?}"
        );
        let last = list.last().unwrap();
        if answer["result"]["stopped"].is_null() {
            // The stop came too late: the answer stands, whole.
            assert_eq!(last["status"], "complete", "round {round}: {last}");
            assert_eq!(last["blocks"][0]["text"], "Done quickly.");
        } else if last["role"] == "assistant" {
            assert_eq!(last["status"], "stopped", "round {round}: {last}");
            assert_eq!(
                last["blocks"],
                json!([]),
                "round {round}: partial text dropped"
            );
        }
    }
    assert_eq!(stopped + finished, 30);
    // The model never saw a stopped answer's text twice or a half one.
    for request in provider.requests() {
        let text = format!("{:?}", request.messages);
        assert!(!text.contains("Done q\""), "{text}");
    }
}

#[tokio::test]
async fn a_restart_mid_turn_offers_resume_and_resuming_finishes_the_turn() {
    let dir = std::env::temp_dir().join(format!("papote-restart-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("papote.db");
    let _ = std::fs::remove_file(&path);

    // First life: a turn streams, then the sidecar dies.
    let first = start_on(
        Arc::new(SqliteStore::open(&path).unwrap()),
        Catalog::default(),
    )
    .await;
    let mut a = Client::connect(first.port).await;
    a.hello().await;
    let conv = a.create().await;
    let topic = format!("conversation/{conv}");
    a.call("sub", json!({ "topic": topic })).await;
    first.provider.push(hang("Partial answ"));
    a.call(
        "conversation.send",
        json!({ "conversation": conv, "text": "Write it" }),
    )
    .await;
    let mut seq = 0;
    a.patches_until(&topic, &mut seq, streams("Partial answ"))
        .await;
    first.accept.abort();
    drop(a);

    // Second life over the same file: the turn is interrupted, a card offers Resume.
    let second = start_on(
        Arc::new(SqliteStore::open(&path).unwrap()),
        Catalog::default(),
    )
    .await;
    let mut b = Client::connect(second.port).await;
    b.hello().await;
    let snap = b.resub(&topic).await;
    seq = snap["seq"].as_u64().unwrap();
    let s = &snap["snapshot"];
    assert_eq!(s["conversation"]["state"], "interrupted", "{s}");
    let cards: Vec<&Value> = s["cards"].as_object().unwrap().values().collect();
    assert_eq!(cards.len(), 1, "{cards:?}");
    assert_eq!(cards[0]["kind"], "turn-failed");
    assert_eq!(cards[0]["data"]["reason"], "interrupted");
    assert_eq!(cards[0]["status"], "pending");
    assert!(
        !s.to_string().contains("Partial answ"),
        "streamed text is not kept: {s}"
    );
    let card = cards[0]["id"].as_str().unwrap().to_owned();

    // A wrong answer kind is refused and changes nothing.
    let wrong = b
        .call(
            "card.answer",
            json!({ "card": card, "answer": { "kind": "budget-paused", "choice": "stop" } }),
        )
        .await;
    assert_eq!(wrong["error"]["code"], -32602, "{wrong}");

    second.provider.push_text("Whole answer.");
    let resumed = b
        .call(
            "card.answer",
            json!({ "card": card, "answer": { "kind": "turn-failed", "choice": "resume" } }),
        )
        .await;
    assert!(resumed["result"]["resumed"].is_string(), "{resumed}");
    b.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;
    let snap = b.resub(&topic).await;
    let list = messages(&snap["snapshot"]);
    let last = list.last().unwrap();
    assert_eq!(last["blocks"][0]["text"], "Whole answer.", "{list:?}");
    assert_eq!(last["status"], "complete");
    let request = second.provider.requests().pop().unwrap();
    assert!(!format!("{:?}", request.messages).contains("Partial answ"));
    // Answered once only.
    let again = b
        .call(
            "card.answer",
            json!({ "card": card, "answer": { "kind": "turn-failed", "choice": "resume" } }),
        )
        .await;
    assert_eq!(again["error"]["code"], -32002, "{again}");

    second.accept.abort();
    drop(b);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn unsub_and_double_sub_change_what_arrives_not_how_often() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let topic = "workspace/default";
    // Unsub of a topic never watched is harmless.
    assert_eq!(
        c.call("unsub", json!({ "topic": topic })).await["result"],
        json!({})
    );
    let first = c.call("sub", json!({ "topic": topic })).await;
    let second = c.call("sub", json!({ "topic": topic })).await;
    assert_eq!(first["result"]["seq"], second["result"]["seq"]);
    c.call(
        "settings.set",
        json!({ "workspace": "default", "settings": { "maxStepsPerTurn": 7 } }),
    )
    .await;
    // The reply below is queued after any patch, so every patch has arrived by then.
    c.call("workspace.list", json!({})).await;
    let patches = c.notes.iter().filter(|m| m["method"] == "patch").count();
    assert_eq!(
        patches, 1,
        "one patch per change, not per sub: {:?}",
        c.notes
    );
    c.notes.clear();

    c.call("unsub", json!({ "topic": topic })).await;
    c.call(
        "settings.set",
        json!({ "workspace": "default", "settings": { "maxStepsPerTurn": 8 } }),
    )
    .await;
    c.call("workspace.list", json!({})).await;
    assert!(c.notes.is_empty(), "no patch after unsub: {:?}", c.notes);
}
