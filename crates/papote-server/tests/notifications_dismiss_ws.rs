//! Dismissing over the socket: `notifications.dismiss` removes entries for good (by ids, a
//! conversation's, or every one up to the newest the person saw, `through`) and reaches every
//! connection as `notifications.dismissed`. A call names exactly one of the three, so an empty
//! one can never clear the bell.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::{Value, json};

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

/// Dismisses with `params`, checks the removed ids, and that both clients heard it when any
/// went.
async fn dismiss(a: &mut Client, b: &mut Client, params: Value, gone: &[&Value]) -> Value {
    let result = a.call("notifications.dismiss", params).await["result"].clone();
    assert_eq!(result["ids"], json!(gone), "{result}");
    if !gone.is_empty() {
        for client in [a, b] {
            let told = client.notification("notifications.dismissed").await;
            assert_eq!(told["params"], result);
        }
    }
    result
}

#[tokio::test]
async fn dismissing_through_an_entry_clears_what_the_person_saw_and_keeps_newer_ones() {
    let (port, provider) = start().await;
    let mut a = Client::connect(port).await;
    a.hello().await;
    let mut b = Client::connect(port).await;
    b.hello().await;
    // Four entries of the `default` workspace, the first read.
    let mut e = Vec::new();
    for text in ["One.", "Two.", "Three.", "Four."] {
        let id = a.create().await;
        provider.push_text("Done.");
        a.call(
            "conversation.send",
            json!({ "conversation": id, "text": text }),
        )
        .await;
        e.push(a.notification("notification").await["params"]["id"].clone());
        b.notification("notification").await;
    }
    a.call("notifications.markRead", json!({ "ids": [e[0]] }))
        .await;

    // Outside any workspace, or in another: none of them.
    let (a, b) = (&mut a, &mut b);
    let outside = json!({ "through": e[2], "outsideWorkspaces": true });
    dismiss(a, b, outside, &[]).await;
    dismiss(
        a,
        b,
        json!({ "through": e[2], "workspace": "nowhere" }),
        &[],
    )
    .await;

    // `through` names an entry already gone: the older ones still go, the newer stay.
    dismiss(a, b, json!({ "ids": [e[1]] }), &[&e[1]]).await;
    let mine = json!({ "through": e[1], "workspace": "default" });
    let result = dismiss(a, b, mine, &[&e[0]]).await;
    assert_eq!(
        (&result["unread"], &result["needsYou"]),
        (&json!(2), &json!(0))
    );

    // The whole bell up to the newest seen: the one raised after it stays.
    dismiss(
        a,
        b,
        json!({ "through": e[2], "outsideWorkspaces": false }),
        &[&e[2]],
    )
    .await;
    let listed = b.call("notifications.list", json!({})).await["result"].clone();
    assert_eq!(listed["notifications"].as_array().unwrap().len(), 1);
    assert_eq!(listed["notifications"][0]["id"], e[3]);
    assert_eq!(listed["unread"], 1);
}

#[tokio::test]
async fn dismissing_names_exactly_one_of_ids_a_conversation_or_through() {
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
    let bad_id = "c_01JD3X9A2K0000000000000000";
    for (params, says) in [
        (json!({}), "none was given"),
        (json!({ "ids": [entry], "conversation": id }), "only one of"),
        (json!({ "ids": [entry], "through": entry }), "only one of"),
        (
            json!({ "conversation": id, "through": entry }),
            "only one of",
        ),
        (json!({ "workspace": "default" }), "only taken with through"),
        (
            json!({ "outsideWorkspaces": true }),
            "only taken with through",
        ),
        (
            json!({ "ids": [entry], "workspace": "default" }),
            "only taken with through",
        ),
        (
            json!({ "conversation": id, "outsideWorkspaces": true }),
            "only taken with through",
        ),
        (
            json!({ "through": entry, "workspace": "default", "outsideWorkspaces": true }),
            "exclude each other",
        ),
        (json!({ "ids": [bad_id] }), ""),
        (json!({ "through": bad_id }), ""),
    ] {
        let bad = c.call("notifications.dismiss", params).await;
        assert_eq!(bad["error"]["code"], -32602, "{bad}");
        let message = bad["error"]["message"].as_str().unwrap();
        assert!(message.contains(says), "{message} should say {says}");
    }
    let listed = c.call("notifications.list", json!({})).await["result"].clone();
    assert_eq!(listed["notifications"][0]["id"], entry);
}
