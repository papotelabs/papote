//! The person's changes to a conversation's life over the socket: `conversation.setState`
//! (done, ended, reopened) and `conversation.delete` / `conversation.restore`, with the
//! deletion completed at the next start.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::sync::Arc;

async fn set_state(c: &mut Client, id: &str, state: &str) -> Value {
    c.call(
        "conversation.setState",
        json!({ "conversation": id, "state": state }),
    )
    .await
}

#[tokio::test]
async fn set_state_marks_done_ends_and_reopens() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = c.create().await;
    c.resub("conversations").await;

    let done = set_state(&mut c, &id, "done").await;
    assert_eq!(done["result"]["conversation"]["state"], "done", "{done}");
    let p = c.patch().await;
    assert_eq!(p["ops"][0]["path"], json!(["conversations", id]));
    assert_eq!(p["ops"][0]["value"]["state"], "done");

    let ended = set_state(&mut c, &id, "ended").await;
    assert_eq!(ended["result"]["conversation"]["state"], "ended");
    let refused = c
        .call(
            "conversation.send",
            json!({ "conversation": id, "text": "Hi" }),
        )
        .await;
    assert_eq!(refused["error"]["code"], -32002, "{refused}");
    let to_done = set_state(&mut c, &id, "done").await;
    assert_eq!(to_done["error"]["code"], -32002, "{to_done}");

    let reopened = set_state(&mut c, &id, "your-turn").await;
    assert_eq!(reopened["result"]["conversation"]["state"], "your-turn");

    let engine_own = set_state(&mut c, &id, "working").await;
    assert_eq!(engine_own["error"]["code"], -32602, "{engine_own}");
    let unknown = set_state(&mut c, &id, "archived").await;
    assert_eq!(unknown["error"]["code"], -32602, "{unknown}");
}

async fn rename(c: &mut Client, id: &str, title: &str) -> Value {
    c.call(
        "conversation.rename",
        json!({ "conversation": id, "title": title }),
    )
    .await
}

#[tokio::test]
async fn rename_trims_and_publishes_on_the_conversation_and_the_lists() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = c.create().await;
    c.resub("conversations").await;

    let renamed = rename(&mut c, &id, "  Fix the runner  ").await;
    assert_eq!(
        renamed["result"]["conversation"]["title"], "Fix the runner",
        "{renamed}"
    );
    let p = c.patch().await;
    assert_eq!(p["topic"], "conversations");
    assert_eq!(p["ops"][0]["path"], json!(["conversations", id]));
    assert_eq!(p["ops"][0]["value"]["title"], "Fix the runner");

    let ws = c.resub("workspace/default").await;
    assert_eq!(
        ws["snapshot"]["conversations"][&id]["title"],
        "Fix the runner"
    );
    let own = c
        .call("sub", json!({ "topic": format!("conversation/{id}") }))
        .await;
    assert_eq!(
        own["result"]["snapshot"]["conversation"]["title"], "Fix the runner",
        "{own}"
    );
}

#[tokio::test]
async fn rename_refuses_a_bad_title_and_an_unknown_conversation() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = c.create().await;

    for title in [
        "",
        "   ",
        "two\nlines",
        "\"Quoted\"",
        "Ends here.",
        &"x".repeat(61),
    ] {
        let bad = rename(&mut c, &id, title).await;
        assert_eq!(bad["error"]["code"], -32602, "{title:?}: {bad}");
    }
    let long_enough = rename(&mut c, &id, &"x".repeat(60)).await;
    assert!(long_enough["result"].is_object(), "{long_enough}");
    let extra = c
        .call(
            "conversation.rename",
            json!({ "conversation": id, "title": "A", "more": 1 }),
        )
        .await;
    assert_eq!(extra["error"]["code"], -32602, "{extra}");
    let unknown = rename(&mut c, "c_00000000000000000000000099", "Title").await;
    assert_eq!(unknown["error"]["code"], -32001, "{unknown}");
}

#[tokio::test]
async fn rename_works_outside_any_workspace() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let created = c.call("conversation.create", json!({})).await;
    let id = created["result"]["conversation"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    c.resub("conversations").await;

    let renamed = rename(&mut c, &id, "Loose thoughts").await;
    assert_eq!(renamed["result"]["conversation"]["title"], "Loose thoughts");
    assert!(renamed["result"]["conversation"]["workspace"].is_null());
    let p = c.patch().await;
    assert_eq!(p["ops"][0]["value"]["title"], "Loose thoughts");
}

#[tokio::test]
async fn delete_hides_restore_brings_back() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = c.create().await;
    c.resub("conversations").await;

    let deleted = c
        .call("conversation.delete", json!({ "conversation": id }))
        .await;
    assert_eq!(deleted["result"], json!({ "undoMs": 10_000 }), "{deleted}");
    let p = c.patch().await;
    assert_eq!(p["topic"], "conversations");
    assert_eq!(p["ops"][0]["path"], json!(["conversations", id]));
    assert_eq!(p["ops"][0]["value"], Value::Null);

    let ws = c.resub("workspace/default").await;
    assert!(ws["snapshot"]["conversations"].get(&id).is_none(), "{ws}");
    let own = c
        .call("sub", json!({ "topic": format!("conversation/{id}") }))
        .await;
    assert_eq!(own["error"]["code"], -32001, "{own}");

    let restored = c
        .call("conversation.restore", json!({ "conversation": id }))
        .await;
    assert_eq!(restored["result"]["conversation"]["id"], id.as_str());
    let ws = c.resub("workspace/default").await;
    assert_eq!(ws["snapshot"]["conversations"][&id]["id"], id.as_str());

    let again = c
        .call("conversation.restore", json!({ "conversation": id }))
        .await;
    assert_eq!(again["error"]["code"], -32001, "{again}");
}

#[tokio::test]
async fn a_sub_after_a_delete_is_not_found_even_while_another_connection_watches_it() {
    let (port, _) = start().await;
    let mut watcher = Client::connect(port).await;
    watcher.hello().await;
    let mut deleter = Client::connect(port).await;
    deleter.hello().await;
    let id = deleter.create().await;
    let topic = format!("conversation/{id}");
    // Both load the view: it is cached in the hub, with the watcher subscribed to it.
    let first = watcher.resub(&topic).await;
    assert_eq!(first["snapshot"]["conversation"]["id"], id.as_str());
    deleter.resub(&topic).await;

    let deleted = deleter
        .call("conversation.delete", json!({ "conversation": id }))
        .await;
    assert!(deleted["result"].is_object(), "{deleted}");

    // The watcher is told to subscribe again: an empty patch after a skipped seq.
    let gap = watcher.patch().await;
    assert_eq!(gap["topic"], topic.as_str());
    assert_eq!(gap["ops"], json!([]), "{gap}");
    assert_eq!(gap["seq"], 2, "{gap}");
    // The cached view is not served to a fresh sub, on either connection.
    for c in [&mut watcher, &mut deleter] {
        let fresh = c.call("sub", json!({ "topic": topic })).await;
        assert_eq!(fresh["error"]["code"], -32001, "{fresh}");
    }
    let send = watcher
        .call(
            "conversation.send",
            json!({ "conversation": id, "text": "Hi" }),
        )
        .await;
    assert_eq!(send["error"]["code"], -32001, "{send}");

    // Restored, it loads again.
    let restored = deleter
        .call("conversation.restore", json!({ "conversation": id }))
        .await;
    assert!(restored["result"].is_object(), "{restored}");
    let back = watcher.resub(&topic).await;
    assert_eq!(back["snapshot"]["conversation"]["id"], id.as_str());
}

#[tokio::test]
async fn a_deletion_pending_at_a_stop_is_completed_at_the_next_start() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papote.db");
    let id = {
        let server = start_bare(
            Arc::new(SqliteStore::open(&path).unwrap()),
            Catalog::default(),
        )
        .await;
        let mut c = Client::connect(server.port).await;
        c.hello().await;
        let id = c.create().await;
        let deleted = c
            .call("conversation.delete", json!({ "conversation": id }))
            .await;
        assert!(deleted["result"].is_object(), "{deleted}");
        server.accept.abort();
        id
    };

    let server = start_bare(
        Arc::new(SqliteStore::open(&path).unwrap()),
        Catalog::default(),
    )
    .await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let restore = c
        .call("conversation.restore", json!({ "conversation": id }))
        .await;
    assert_eq!(restore["error"]["code"], -32001, "{restore}");
    let all = c.resub("conversations").await;
    assert!(all["snapshot"]["conversations"].get(&id).is_none());
}
