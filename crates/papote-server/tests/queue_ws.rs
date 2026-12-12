//! Queued messages over the WebSocket: a send while a turn runs is queued, a stop then starts
//! the turn that reads it, and `conversation.sendQueued` starts one from those left waiting.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Client, start};
use papote_core::fakes::Script;
use papote_core::provider::ProviderEvent;
use serde_json::{Value, json};

/// Whether `op` sets a whole message that is `complete`, with `text` as its first block.
fn completes(op: &Value, text: &str) -> bool {
    op["value"]["status"] == "complete" && op["value"]["blocks"][0]["text"] == text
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
async fn stop_with_a_queued_message_starts_the_turn_that_reads_it() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let conv = c.create().await;
    let topic = format!("conversation/{conv}");
    let mut seq = c.resub(&topic).await["seq"].as_u64().unwrap();
    provider.push(Script::Hang(vec![Ok(ProviderEvent::TextDelta(
        "A long st".into(),
    ))]));
    let sent = c
        .call(
            "conversation.send",
            json!({ "conversation": conv, "text": "Tell me a story" }),
        )
        .await;
    let first = sent["result"]["turn"].clone();
    assert!(first.is_string(), "{sent}");
    c.patches_until(&topic, &mut seq, |op| op["value"]["text"] == "A long st")
        .await;

    let queued = c
        .call(
            "conversation.send",
            json!({ "conversation": conv, "text": "Make it short" }),
        )
        .await;
    let id = queued["result"]["queued"].as_str().unwrap().to_owned();
    provider.push_text("A short one.");
    let stopped = c
        .call("conversation.stop", json!({ "conversation": conv }))
        .await;
    assert_eq!(stopped["result"]["stopped"], first, "{stopped}");

    // The queued message leaves, is set again read, and the next turn answers it.
    let patches = c
        .patches_until(&topic, &mut seq, |op| completes(op, "A short one."))
        .await;
    let ops: Vec<&Value> = patches
        .iter()
        .flat_map(|p| p["ops"].as_array().unwrap())
        .collect();
    let left = ops
        .iter()
        .any(|op| op["path"] == json!(["messages", id]) && op["value"].is_null());
    assert!(left, "null at the queued id: {ops:?}");
    let snap = c.resub(&topic).await;
    let list = messages(&snap["snapshot"]);
    let read = list
        .iter()
        .find(|m| m["blocks"][0]["text"] == "Make it short")
        .unwrap();
    assert_eq!(read["status"], "complete");
    assert_ne!(read["turnId"], first);
    assert_ne!(read["id"], id);
}

#[tokio::test]
async fn send_queued_needs_messages_left_waiting_on_the_persons_turn() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let conv = c.create().await;
    let none = c
        .call("conversation.sendQueued", json!({ "conversation": conv }))
        .await;
    assert_eq!(none["error"]["code"], -32002, "{none}");
    let bad = c
        .call(
            "conversation.unqueue",
            json!({ "conversation": conv, "message": "m_00000000000000000000000000" }),
        )
        .await;
    assert_eq!(bad["error"]["code"], -32002, "{bad}");
    let unknown = c
        .call("conversation.unqueue", json!({ "conversation": conv }))
        .await;
    assert_eq!(unknown["error"]["code"], -32602, "{unknown}");
}
