//! The bell over the socket (row 190 of MVP scope): a finished turn and a question reach
//! **every** connection as `notification`, whatever it watches; `notifications.list` pages
//! them with the unread count; marking read reaches the other connections as
//! `notifications.read`, a whole conversation's at once with `markAllRead { conversation }`;
//! answering a needs-you card reaches them as `notifications.settled`; dismissing removes
//! entries for good and reaches them as `notifications.dismissed`; the bell survives a
//! restart.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use papote_store_sqlite::SqliteStore;
use serde_json::json;
use std::sync::Arc;

#[tokio::test]
async fn a_finished_turn_reaches_every_connection_and_read_state_follows() {
    let (port, provider) = start().await;
    let mut a = Client::connect(port).await;
    a.hello().await;
    // `b` watches nothing.
    let mut b = Client::connect(port).await;
    b.hello().await;

    let id = a.create().await;
    provider.push_text("Done: the build is green.");
    a.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Fix the build." }),
    )
    .await;
    let seen_a = a.notification("notification").await["params"].clone();
    let seen_b = b.notification("notification").await["params"].clone();
    assert_eq!(seen_a, seen_b);
    assert_eq!(seen_b["kind"], "turn-finished");
    assert_eq!(seen_b["workspace"], "default");
    assert_eq!(seen_b["conversation"], id.as_str());
    assert_eq!(seen_b["title"], "Fix the build");
    assert_eq!(seen_b["body"], "Done: the build is green.");
    assert_eq!(seen_b["read"], false);
    assert!(seen_b["id"].as_str().unwrap().starts_with("n_"));

    let listed = a.call("notifications.list", json!({})).await["result"].clone();
    assert_eq!(listed["unread"], 1);
    assert_eq!(listed["needsYou"], 0);
    assert_eq!(listed["more"], false);
    assert_eq!(listed["notifications"][0], seen_b);

    let read = a
        .call("notifications.markRead", json!({ "ids": [seen_b["id"]] }))
        .await;
    assert_eq!(
        read["result"],
        json!({ "ids": [seen_b["id"]], "unread": 0, "needsYou": 0 })
    );
    let told = b.notification("notifications.read").await;
    assert_eq!(told["params"], read["result"]);

    // Nothing left unread: nothing changes, nothing is sent.
    let all = a.call("notifications.markAllRead", json!({})).await;
    assert_eq!(
        all["result"],
        json!({ "ids": [], "unread": 0, "needsYou": 0 })
    );
    let listed = b.call("notifications.list", json!({ "limit": 5 })).await["result"].clone();
    assert_eq!(listed["notifications"][0]["read"], true);
}

#[tokio::test]
async fn opening_a_conversation_reads_all_of_its_entries_and_only_them() {
    let (port, provider) = start().await;
    let mut a = Client::connect(port).await;
    a.hello().await;
    let mut b = Client::connect(port).await;
    b.hello().await;
    let mut finished = Vec::new();
    for text in ["One.", "Two."] {
        let id = a.create().await;
        provider.push_text("Done.");
        a.call(
            "conversation.send",
            json!({ "conversation": id, "text": text }),
        )
        .await;
        let n = a.notification("notification").await["params"].clone();
        b.notification("notification").await;
        finished.push((id, n["id"].clone()));
    }

    let read = a
        .call(
            "notifications.markAllRead",
            json!({ "conversation": finished[0].0 }),
        )
        .await;
    assert_eq!(
        read["result"],
        json!({ "ids": [finished[0].1], "unread": 1, "needsYou": 0 })
    );
    let told = b.notification("notifications.read").await;
    assert_eq!(told["params"], read["result"]);

    // Its workspace too: both must match.
    let elsewhere = a
        .call(
            "notifications.markAllRead",
            json!({ "workspace": "nowhere", "conversation": finished[1].0 }),
        )
        .await;
    assert_eq!(elsewhere["result"]["ids"], json!([]));
    let bad = a
        .call(
            "notifications.markAllRead",
            json!({ "conversation": finished[1].1 }),
        )
        .await;
    assert_eq!(bad["error"]["code"], -32602, "{bad}");
}

#[tokio::test]
async fn a_question_raises_needs_you_with_its_card() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = c.create().await;
    provider.push_tool_call(
        "toolu_1",
        "papote__ask",
        json!({ "questions": [{ "question": "Which database?", "header": "Database",
            "options": [{ "label": "SQLite", "description": "One file" },
                { "label": "Postgres", "description": "A server" }] }] }),
    );
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Set up storage." }),
    )
    .await;
    let n = c.notification("notification").await["params"].clone();
    assert_eq!(n["kind"], "needs-you");
    assert!(n["card"].as_str().unwrap().starts_with("k_"), "{n}");
    // The question card itself, not a turn-failed one.
    assert!(
        n["body"].as_str().unwrap().contains("Which database?"),
        "{n}"
    );
    let listed = c.call("notifications.list", json!({})).await["result"].clone();
    assert_eq!(
        (&listed["unread"], &listed["needsYou"]),
        (&json!(1), &json!(1))
    );

    // `b` watches nothing and still hears the card was answered.
    let mut b = Client::connect(port).await;
    b.hello().await;
    provider.push_text("SQLite it is.");
    let answered = c
        .call(
            "card.answer",
            json!({ "card": n["card"], "answer": { "kind": "question", "answers": [
                { "index": 0, "selected": ["SQLite"] }] } }),
        )
        .await;
    assert!(answered.get("error").is_none(), "{answered}");
    let told = b.notification("notifications.settled").await["params"].clone();
    assert_eq!(told["ids"], json!([n["id"]]));
    assert_eq!(told["settled"]["status"], "answered");
    assert_eq!(told["settled"]["summary"], "SQLite");
    assert!(told["settled"]["at"].is_number(), "{told}");
    assert_eq!(told["needsYou"], 0);
    let listed = c.call("notifications.list", json!({})).await["result"].clone();
    let entry = listed["notifications"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == n["id"])
        .unwrap()
        .clone();
    assert_eq!(entry["settled"], told["settled"]);
    assert_eq!(entry["read"], false);
    assert_eq!(listed["needsYou"], 0);
}

#[tokio::test]
async fn dismissing_removes_entries_for_every_connection() {
    let (port, provider) = start().await;
    let mut a = Client::connect(port).await;
    a.hello().await;
    let mut b = Client::connect(port).await;
    b.hello().await;
    let first = a.create().await;
    let second = a.create().await;
    // Two entries of `first`, then one of `second`.
    let mut entries = Vec::new();
    for (id, text) in [(&first, "One."), (&first, "Two."), (&second, "Three.")] {
        provider.push_text("Done.");
        a.call(
            "conversation.send",
            json!({ "conversation": id, "text": text }),
        )
        .await;
        entries.push(a.notification("notification").await["params"]["id"].clone());
        b.notification("notification").await;
    }
    a.call("notifications.markRead", json!({ "ids": [entries[0]] }))
        .await;

    // Nothing to remove: nothing changes, nothing is sent (the first `dismissed` `b` hears
    // below is the next call's).
    let unknown = "n_01JD3X9A2K0000000000000000";
    let none = a
        .call("notifications.dismiss", json!({ "ids": [unknown] }))
        .await;
    assert_eq!(
        none["result"],
        json!({ "ids": [], "unread": 2, "needsYou": 0 })
    );
    let elsewhere = "c_01JD3X9A2K0000000000000000";
    let none = a
        .call(
            "notifications.dismiss",
            json!({ "conversation": elsewhere }),
        )
        .await;
    assert_eq!(none["result"]["ids"], json!([]));

    let by_ids = a
        .call(
            "notifications.dismiss",
            json!({ "ids": [entries[2], unknown] }),
        )
        .await;
    assert_eq!(
        by_ids["result"],
        json!({ "ids": [entries[2]], "unread": 1, "needsYou": 0 })
    );
    for client in [&mut a, &mut b] {
        let told = client.notification("notifications.dismissed").await;
        assert_eq!(told["params"], by_ids["result"]);
    }

    // A conversation's entries go, the read one included.
    let by_conversation = a
        .call("notifications.dismiss", json!({ "conversation": first }))
        .await;
    assert_eq!(
        by_conversation["result"],
        json!({ "ids": [entries[0], entries[1]], "unread": 0, "needsYou": 0 })
    );
    for client in [&mut a, &mut b] {
        let told = client.notification("notifications.dismissed").await;
        assert_eq!(told["params"], by_conversation["result"]);
    }
    let listed = b.call("notifications.list", json!({})).await["result"].clone();
    assert_eq!(listed["notifications"], json!([]));
    assert_eq!(listed["unread"], 0);
}

#[tokio::test]
async fn dismissing_names_ids_or_a_conversation_never_both_nor_none() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = c.create().await;
    provider.push_text("Done.");
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Go." }),
    )
    .await;
    let entry = c.notification("notification").await["params"]["id"].clone();
    for params in [
        json!({}),
        json!({ "ids": [entry], "conversation": id }),
        json!({ "ids": [entry], "workspace": "default" }),
        json!({ "ids": ["c_01JD3X9A2K0000000000000000"] }),
    ] {
        let bad = c.call("notifications.dismiss", params).await;
        assert_eq!(bad["error"]["code"], -32602, "{bad}");
    }
    let listed = c.call("notifications.list", json!({})).await["result"].clone();
    assert_eq!(listed["notifications"][0]["id"], entry);
}

#[tokio::test]
async fn bad_params_are_refused() {
    let (port, _provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let bad = c
        .call(
            "notifications.markRead",
            json!({ "ids": ["c_01JD3X9A2K0000000000000000"] }),
        )
        .await;
    assert_eq!(bad["error"]["code"], -32602, "{bad}");
    let bad = c
        .call("notifications.list", json!({ "workspace": "dev" }))
        .await;
    assert_eq!(bad["error"]["code"], -32602, "{bad}");
}

#[tokio::test]
async fn the_bell_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papote.db");
    let first = start_bare(
        Arc::new(SqliteStore::open(&path).unwrap()),
        Catalog::default(),
    )
    .await;
    let mut c = Client::connect(first.port).await;
    c.hello().await;
    let id = c.create().await;
    first.provider.push_text("Hi.");
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Hello." }),
    )
    .await;
    c.notification("notification").await;
    // A second entry, dismissed: it stays gone.
    first.provider.push_text("Again.");
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Once more." }),
    )
    .await;
    let gone = c.notification("notification").await["params"]["id"].clone();
    let dismissed = c
        .call("notifications.dismiss", json!({ "ids": [gone] }))
        .await;
    assert_eq!(dismissed["result"]["ids"], json!([gone]));
    first.accept.abort();

    let second = start_bare(
        Arc::new(SqliteStore::open(&path).unwrap()),
        Catalog::default(),
    )
    .await;
    let mut c = Client::connect(second.port).await;
    c.hello().await;
    let listed = c.call("notifications.list", json!({})).await["result"].clone();
    assert_eq!(listed["unread"], 1);
    assert_eq!(listed["notifications"].as_array().unwrap().len(), 1);
    assert_eq!(listed["notifications"][0]["kind"], "turn-finished");
}
