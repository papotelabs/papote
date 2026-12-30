//! Over the WebSocket: the person's own actions reach the Activity feed, an agent reads the
//! feed with `papote.read_activity` (the entries, never a secret), and `activity.list` filters
//! by interface, kind prefix and conversation.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::sync::Arc;

#[tokio::test]
async fn a_sent_message_is_listed_by_kind_and_read_by_an_agent() {
    let server = start_bare(
        Arc::new(SqliteStore::open_in_memory().unwrap()),
        Catalog::default(),
    )
    .await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let id = c.create().await;
    let topic = format!("conversation/{id}");
    c.call("sub", json!({ "topic": topic })).await;

    server.provider.push_tool_call(
        "toolu_1",
        "papote__read_activity",
        json!({ "kind": "user.", "conversation": id }),
    );
    server.provider.push_text("Read.");
    let send = json!({ "conversation": id, "text": "Show the feed." });
    assert!(
        c.call("conversation.send", send)
            .await
            .get("error")
            .is_none()
    );
    let mut seq = 0;
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;

    // The RPC filters: the message is there, found by a prefix of its kind.
    let listed = c
        .call(
            "activity.list",
            json!({ "workspace": "default", "interface": "user", "kind": "user.mess" }),
        )
        .await;
    let entries = listed["result"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{listed}");
    assert_eq!(entries[0]["kind"], "user.message");
    assert_eq!(entries[0]["conversation"], id);
    let other = c
        .call(
            "activity.list",
            json!({ "workspace": "default", "conversation": "nope" }),
        )
        .await;
    assert!(other["result"]["entries"].as_array().unwrap().is_empty());

    // The agent's read: what the model was sent back lists the same entry.
    let request = server.provider.requests().pop().unwrap();
    let block = serde_json::to_value(&request.messages.last().unwrap().blocks[0]).unwrap();
    assert_eq!(block["isError"], false, "{block}");
    let text = block["content"].as_str().unwrap();
    let json_start = text.find('{').unwrap();
    let read: Value = serde_json::from_str(&text[json_start..]).unwrap();
    let kinds: Vec<&str> = read["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["kind"].as_str())
        .collect();
    assert!(kinds.contains(&"user.message"), "{read}");
    assert!(read["next"].is_null(), "{read}");
}
