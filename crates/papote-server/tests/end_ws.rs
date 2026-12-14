//! `conversation.endPlan` and `conversation.end` over the socket: their params and refusals.
//! No plugin fills `conversation.workingFolder` here, so no conversation has end actions; the
//! actions themselves are the engine's tests (`engine/tests/end.rs`).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::json;

#[tokio::test]
async fn a_conversation_without_a_folder_of_its_own_has_no_end_actions() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let created = c
        .call("conversation.create", json!({ "workspace": "default" }))
        .await;
    let id = created["result"]["conversation"]["id"].clone();
    for method in ["conversation.endPlan", "conversation.end"] {
        let r = c
            .call(method, json!({ "conversation": id, "action": "discard" }))
            .await;
        assert_eq!(r["error"]["code"], -32602, "{method}: {r}");
        // Bad options are refused before anything else.
        let r = c
            .call(
                method,
                json!({ "conversation": id, "action": "discard", "options": { "how": 3 } }),
            )
            .await;
        assert_eq!(r["error"]["code"], -32602, "{method}: {r}");
        let r = c
            .call(
                method,
                json!({ "conversation": id, "action": "discard", "card": "x" }),
            )
            .await;
        assert_eq!(r["error"]["code"], -32602, "{method}: unknown key: {r}");
        let r = c.call(method, json!({ "conversation": id })).await;
        assert_eq!(r["error"]["code"], -32602, "{method}: no action: {r}");
        let unknown = "c_01ARZ3NDEKTSV4RRFFQ69G5FAV";
        let r = c
            .call(
                method,
                json!({ "conversation": unknown, "action": "discard" }),
            )
            .await;
        assert_eq!(r["error"]["code"], -32001, "{method}: {r}");
    }
    // Nothing changed.
    let r = c
        .call(
            "conversation.setState",
            json!({ "conversation": id, "state": "your-turn" }),
        )
        .await;
    assert_eq!(r["result"]["conversation"]["state"], "your-turn", "{r}");
}
