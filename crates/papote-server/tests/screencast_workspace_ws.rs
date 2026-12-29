//! `screencast.*` from a workspace's view naming the page of a conversation of another workspace,
//! or of none: answered exactly as for a conversation that does not exist (code, message and
//! data, the id aside), so the view never learns that it is there, and the browser never hears
//! of it. The methods after `start` name a stream, never a conversation: one never started is
//! not found alike, whoever's page it would have shown.

use crate::hostile_screencast_ws::{client, code, mouse, setup, start, watch};
use serde_json::{Value, json};

/// A conversation nobody has.
const UNKNOWN: &str = "c_01HZX3K9Q4M7T2B8C5D6E7F8GZ";

fn id_of(created: &Value) -> String {
    created["result"]["conversation"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{created}"))
        .to_owned()
}

#[tokio::test]
async fn another_workspaces_conversation_is_answered_as_one_that_does_not_exist() {
    let s = setup().await;
    let mut c = client(s.server.port).await;
    let other = c.call("workspace.create", json!({ "name": "Other" })).await;
    let other = other["result"]["workspace"]["slug"]
        .as_str()
        .unwrap_or_else(|| panic!("{other}"))
        .to_owned();
    let theirs = c
        .call("conversation.create", json!({ "workspace": other }))
        .await;
    let theirs = id_of(&theirs);
    let homeless = id_of(&c.call("conversation.create", json!({})).await);

    let unknown = c
        .call(
            "screencast.start",
            start(json!({ "conversation": UNKNOWN })),
        )
        .await;
    assert_eq!(code(&unknown), -32001, "{unknown}");
    assert_eq!(
        unknown["error"]["data"]["reason"], "unknown-conversation",
        "{unknown}"
    );
    for foreign in [&theirs, &homeless] {
        let reply = c
            .call(
                "screencast.start",
                start(json!({ "conversation": foreign })),
            )
            .await;
        assert_eq!(
            reply["error"]
                .to_string()
                .replace(foreign.as_str(), UNKNOWN),
            unknown["error"].to_string(),
            "{reply}"
        );
    }

    // No stream was made for them: each method naming the stream they would have had is not
    // found, as for a stream that never was.
    for (method, params) in [
        ("screencast.ack", json!({ "stream": 1, "frame": 1 })),
        ("screencast.mouse", mouse(1, 1.0, 1.0)),
        (
            "screencast.key",
            json!({ "stream": 1, "kind": "down", "key": "a" }),
        ),
        ("screencast.text", json!({ "stream": 1, "text": "hi" })),
        ("screencast.takeOver", json!({ "stream": 1, "on": true })),
        ("screencast.stop", json!({ "stream": 1 })),
    ] {
        let reply = c.call(method, params).await;
        assert_eq!(code(&reply), -32001, "{method}: {reply}");
        let said = reply["error"].to_string();
        assert!(
            !said.contains(&theirs) && !said.contains(&other) && !said.contains(&homeless),
            "{method}: {said}"
        );
    }
    // The browser was asked nothing before: the first stream it makes is number 1.
    assert_eq!(watch(&mut c, json!("person")).await, 1);
}
