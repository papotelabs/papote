//! `conversation.rate` and `conversation.unrate` over the socket: a rating of a reply and of
//! the conversation reaches the snapshot, is edited and removed, and hostile params are refused.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Client, start};
use serde_json::{Value, json};
use std::time::Duration;

/// A conversation with one finished turn: its id and the id of the agent's reply.
async fn finished(
    c: &mut Client,
    provider: &papote_core::fakes::ScriptedProvider,
) -> (String, String) {
    let id = c.create().await;
    provider.push_text("Noted.");
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Remember pnpm." }),
    )
    .await;
    for _ in 0..200 {
        let snap = c.resub(&format!("conversation/{id}")).await;
        let s = &snap["snapshot"];
        if s["conversation"]["state"] == "your-turn" {
            let reply = s["messages"]
                .as_object()
                .unwrap()
                .values()
                .find(|m| m["role"] == "assistant")
                .unwrap()["id"]
                .as_str()
                .unwrap()
                .to_owned();
            return (id, reply);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the turn of {id} never ended");
}

async fn feedback_of(c: &mut Client, id: &str) -> Value {
    c.resub(&format!("conversation/{id}")).await["snapshot"]["feedback"].clone()
}

#[tokio::test]
async fn a_reply_and_the_conversation_are_rated_edited_and_unrated() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let (id, reply) = finished(&mut c, &provider).await;

    let rated = c
        .call(
            "conversation.rate",
            json!({ "conversation": id, "message": reply, "rating": "down", "comment": " vague " }),
        )
        .await;
    let result = &rated["result"];
    assert_eq!(result["rating"], "down", "{rated}");
    assert_eq!(result["comment"], "vague");
    assert_eq!(result["message"], reply.as_str());
    let whole = c
        .call(
            "conversation.rate",
            json!({ "conversation": id, "rating": "up" }),
        )
        .await;
    assert!(whole["result"].get("message").is_none(), "{whole}");
    let feedback = feedback_of(&mut c, &id).await;
    assert_eq!(feedback["conversation"]["rating"], "up", "{feedback}");
    assert_eq!(feedback[reply.as_str()]["comment"], "vague");

    let edited = c
        .call(
            "conversation.rate",
            json!({ "conversation": id, "message": reply, "rating": "up" }),
        )
        .await;
    assert_eq!(edited["result"]["rating"], "up");
    assert!(edited["result"].get("comment").is_none(), "{edited}");

    let removed = c
        .call(
            "conversation.unrate",
            json!({ "conversation": id, "message": reply }),
        )
        .await;
    assert_eq!(removed["result"], Value::Null, "{removed}");
    let feedback = feedback_of(&mut c, &id).await;
    // The server's copy of the topic keeps the `null` of a removal; a client reads it as absent.
    assert!(feedback[reply.as_str()].is_null(), "{feedback}");
    assert!(feedback.get("conversation").is_some());
    let again = c
        .call(
            "conversation.unrate",
            json!({ "conversation": id, "message": reply }),
        )
        .await;
    assert_eq!(again["error"]["code"], -32001, "{again}");
}

#[tokio::test]
async fn hostile_ratings_are_refused() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let (id, reply) = finished(&mut c, &provider).await;
    let user = c.resub(&format!("conversation/{id}")).await["snapshot"]["messages"]
        .as_object()
        .unwrap()
        .values()
        .find(|m| m["role"] == "user")
        .unwrap()["id"]
        .clone();
    let ghost = "c_01J00000000000000000000000";
    let long = "x".repeat(2_001);

    let bad = [
        ("conversation.rate", json!({})),
        ("conversation.rate", json!({ "conversation": id })),
        (
            "conversation.rate",
            json!({ "conversation": id, "rating": "meh" }),
        ),
        (
            "conversation.rate",
            json!({ "conversation": id, "rating": 1 }),
        ),
        (
            "conversation.rate",
            json!({ "conversation": id, "rating": "up", "extra": 1 }),
        ),
        (
            "conversation.rate",
            json!({ "conversation": id, "rating": "up", "message": "../x" }),
        ),
        (
            "conversation.rate",
            json!({ "conversation": id, "rating": "up", "comment": 5 }),
        ),
        (
            "conversation.rate",
            json!({ "conversation": id, "rating": "up", "message": user }),
        ),
        (
            "conversation.rate",
            json!({ "conversation": id, "message": reply, "rating": "up", "comment": long }),
        ),
        ("conversation.unrate", json!({})),
        (
            "conversation.unrate",
            json!({ "conversation": id, "rating": "up" }),
        ),
    ];
    for (method, params) in bad {
        let reply = c.call(method, params.clone()).await;
        assert_eq!(reply["error"]["code"], -32602, "{method} {params}: {reply}");
    }
    let unknown = c
        .call(
            "conversation.rate",
            json!({ "conversation": ghost, "rating": "up" }),
        )
        .await;
    assert_eq!(unknown["error"]["code"], -32001, "{unknown}");
    assert_eq!(feedback_of(&mut c, &id).await, json!({}));
}
