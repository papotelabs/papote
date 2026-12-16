//! The person's tags on a conversation over the socket: `conversation.setTags` replaces the
//! whole list by the rules of `papote.tag` and publishes the header on the lists.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::{Value, json};

async fn set_tags(c: &mut Client, id: &str, tags: Value) -> Value {
    c.call(
        "conversation.setTags",
        json!({ "conversation": id, "tags": tags }),
    )
    .await
}

#[tokio::test]
async fn set_tags_normalises_and_publishes_on_the_conversation_and_the_lists() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = c.create().await;
    c.resub("conversations").await;

    let set = set_tags(&mut c, &id, json!([" Needs  Review ", "BUG", "bug"])).await;
    assert_eq!(
        set["result"],
        json!({ "tags": ["needs-review", "bug"] }),
        "{set}"
    );
    let p = c.patch().await;
    assert_eq!(p["topic"], "conversations");
    assert_eq!(p["ops"][0]["path"], json!(["conversations", id]));
    assert_eq!(p["ops"][0]["value"]["tags"], json!(["needs-review", "bug"]));

    let ws = c.resub("workspace/default").await;
    assert_eq!(
        ws["snapshot"]["conversations"][&id]["tags"],
        json!(["needs-review", "bug"])
    );
    let own = c
        .call("sub", json!({ "topic": format!("conversation/{id}") }))
        .await;
    assert_eq!(
        own["result"]["snapshot"]["conversation"]["tags"],
        json!(["needs-review", "bug"]),
        "{own}"
    );

    let cleared = set_tags(&mut c, &id, json!([])).await;
    assert_eq!(cleared["result"], json!({ "tags": [] }), "{cleared}");
}

#[tokio::test]
async fn set_tags_refuses_a_bad_list_and_an_unknown_conversation() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = c.create().await;

    let thirteen: Vec<String> = (0..13).map(|i| format!("t{i}")).collect();
    for bad in [
        json!(["ok", "   "]),
        json!(["x".repeat(33)]),
        json!(thirteen),
    ] {
        let refused = set_tags(&mut c, &id, bad.clone()).await;
        assert_eq!(refused["error"]["code"], -32602, "{bad}: {refused}");
    }
    let twelve: Vec<String> = (0..12).map(|i| format!("t{i}")).collect();
    let full = set_tags(&mut c, &id, json!(twelve)).await;
    assert_eq!(full["result"]["tags"], json!(twelve), "{full}");
    let extra = c
        .call(
            "conversation.setTags",
            json!({ "conversation": id, "tags": [], "more": 1 }),
        )
        .await;
    assert_eq!(extra["error"]["code"], -32602, "{extra}");
    let unknown = set_tags(&mut c, "c_00000000000000000000000099", json!(["a"])).await;
    assert_eq!(unknown["error"]["code"], -32001, "{unknown}");
}
