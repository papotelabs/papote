//! `conversation.export` over the socket: the document of a finished turn, its file name,
//! a token the person pasted left out, and the refusals.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::{Value, json};

/// Token-shaped, not a real key.
const FAKE_KEY: &str = "sk-ant-api03-notarealkey0123456789abcdef";

async fn export(c: &mut Client, params: Value) -> Value {
    c.call("conversation.export", params).await
}

#[tokio::test]
async fn export_answers_the_document_and_a_file_name() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = c.create().await;
    let topic = format!("conversation/{id}");
    let sub = c.resub(&topic).await;
    let mut seq = sub["seq"].as_u64().unwrap();

    provider.push_text("Done.");
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": format!("Log in with {FAKE_KEY}") }),
    )
    .await;
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;
    c.call(
        "conversation.rename",
        json!({ "conversation": id, "title": "Fix the runner" }),
    )
    .await;

    let answer = export(&mut c, json!({ "conversation": id })).await;
    let result = &answer["result"];
    assert_eq!(
        result["suggestedFileName"], "fix-the-runner.papote-conversation.json",
        "{answer}"
    );
    let doc = &result["document"];
    assert_eq!(
        (&doc["format"], &doc["version"]),
        (&json!("papote-conversation"), &json!(1))
    );
    assert_eq!(doc["papoteVersion"], env!("CARGO_PKG_VERSION"));
    assert_eq!(doc["conversation"]["id"], id);
    assert_eq!(doc["conversation"]["title"], "Fix the runner");
    assert_eq!(doc["agents"], json!(["assistant"]));
    let turns = doc["turns"].as_array().unwrap();
    assert_eq!(turns.len(), 1, "{doc}");
    let messages = turns[0]["messages"].as_array().unwrap();
    assert_eq!(messages[0]["role"], "user");
    assert_eq!(messages[0]["blocks"][0]["text"], "Log in with [redacted]");
    assert_eq!(messages[1]["blocks"][0]["text"], "Done.");
    assert!(!answer.to_string().contains(FAKE_KEY));
}

#[tokio::test]
async fn export_refuses_an_unknown_conversation_and_bad_params() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = c.create().await;

    let unknown = export(
        &mut c,
        json!({ "conversation": "c_00000000000000000000000099" }),
    )
    .await;
    assert_eq!(unknown["error"]["code"], -32001, "{unknown}");
    let extra = export(&mut c, json!({ "conversation": id, "more": 1 })).await;
    assert_eq!(extra["error"]["code"], -32602, "{extra}");
    let missing = export(&mut c, json!({})).await;
    assert_eq!(missing["error"]["code"], -32602, "{missing}");
}
