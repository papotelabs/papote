//! Conversations outside any workspace over the socket: `conversation.create` without a
//! workspace, the `conversations` topic, and `conversation.move` with its refusals.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use serde_json::{Value, json};

/// A conversation outside any workspace; returns its id.
async fn create_home(c: &mut Client, params: Value) -> String {
    let created = c.call("conversation.create", params).await;
    let conv = &created["result"]["conversation"];
    assert_eq!(conv["workspace"], Value::Null, "{created}");
    conv["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn create_without_a_workspace_and_list_every_conversation() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let in_default = c.create().await;

    let all = c.call("sub", json!({ "topic": "conversations" })).await;
    assert_eq!(all["result"]["seq"], 0, "{all}");
    let listed = &all["result"]["snapshot"]["conversations"];
    assert_eq!(listed[&in_default]["workspace"], "default");

    let absent = create_home(&mut c, json!({})).await;
    let p = c.patch().await;
    assert_eq!(p["topic"], "conversations");
    assert_eq!(p["seq"], 1);
    assert_eq!(p["ops"][0]["op"], "set");
    assert_eq!(p["ops"][0]["path"], json!(["conversations", absent]));
    assert_eq!(p["ops"][0]["value"]["workspace"], Value::Null);

    let null = create_home(&mut c, json!({ "workspace": null })).await;
    assert_ne!(absent, null);
    let none_params = c.call("conversation.create", Value::Null).await;
    assert_eq!(
        none_params["result"]["conversation"]["workspace"],
        Value::Null
    );

    let unknown = c
        .call("conversation.create", json!({ "workspace": "nope" }))
        .await;
    assert_eq!(unknown["error"]["code"], -32001);
    let extra = c
        .call("conversation.create", json!({ "workspace": null, "x": 1 }))
        .await;
    assert_eq!(extra["error"]["code"], -32602);

    let snap = c.resub("conversations").await;
    let listed = snap["snapshot"]["conversations"].as_object().unwrap();
    assert_eq!(listed.len(), 4);
    let ws = c.resub("workspace/default").await;
    let in_ws = ws["snapshot"]["conversations"].as_object().unwrap();
    assert_eq!(in_ws.keys().collect::<Vec<_>>(), [&in_default]);
}

#[tokio::test]
async fn move_into_a_workspace_publishes_everywhere_and_is_one_way() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = create_home(&mut c, json!({})).await;
    provider.push_text("Hello.");
    let topic = format!("conversation/{id}");
    let snap = c.resub(&topic).await;
    let mut seq = snap["seq"].as_u64().unwrap();
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Hi" }),
    )
    .await;
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;

    c.resub("conversations").await;
    c.resub("workspace/default").await;
    let moved = c
        .call(
            "conversation.move",
            json!({ "conversation": id, "workspace": "default" }),
        )
        .await;
    let conv = &moved["result"]["conversation"];
    assert_eq!(conv["workspace"], "default", "{moved}");
    assert_eq!(conv["title"], "Hi");

    let mut topics = Vec::new();
    for _ in 0..3 {
        let p = c.patch().await;
        assert_eq!(p["ops"][0]["value"]["workspace"], "default", "{p}");
        topics.push(p["topic"].as_str().unwrap().to_owned());
    }
    topics.sort();
    assert_eq!(
        topics,
        [
            "conversation/".to_owned() + &id,
            "conversations".into(),
            "workspace/default".into()
        ]
    );

    let again = c
        .call(
            "conversation.move",
            json!({ "conversation": id, "workspace": "default" }),
        )
        .await;
    assert_eq!(again["error"]["code"], -32002);
    let snap = c.resub(&topic).await;
    assert_eq!(snap["snapshot"]["messages"].as_object().unwrap().len(), 2);
}

#[tokio::test]
async fn move_refuses_unknown_records_bad_params_and_a_waiting_card() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = create_home(&mut c, json!({})).await;

    let call = |workspace: &str| json!({ "conversation": id, "workspace": workspace });
    let unknown_ws = c.call("conversation.move", call("nope")).await;
    assert_eq!(unknown_ws["error"]["code"], -32001);
    let ghost = json!({ "conversation": "c_00000000000000000000000099", "workspace": "default" });
    let unknown_conv = c.call("conversation.move", ghost).await;
    assert_eq!(unknown_conv["error"]["code"], -32001);
    let missing = c
        .call("conversation.move", json!({ "conversation": id }))
        .await;
    assert_eq!(missing["error"]["code"], -32602);
    let null = json!({ "conversation": id, "workspace": null });
    assert_eq!(
        c.call("conversation.move", null).await["error"]["code"],
        -32602
    );

    provider.push_tool_call(
        "toolu_1",
        "papote__ask",
        json!({ "questions": [ { "question": "Which?", "header": "Pick",
            "options": [ { "label": "A", "description": "a" },
                         { "label": "B", "description": "b" } ] } ] }),
    );
    let topic = format!("conversation/{id}");
    let snap = c.resub(&topic).await;
    let mut seq = snap["seq"].as_u64().unwrap();
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Ask me" }),
    )
    .await;
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "needs-you"))
        .await;
    // `needs-you` is published while the turn still holds the conversation: a move then is
    // `-32003` (busy, retry), as the shell would; the waiting card's refusal comes after.
    let mut waiting = c.call("conversation.move", call("default")).await;
    for _ in 0..100 {
        if waiting["error"]["code"] != -32003 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        waiting = c.call("conversation.move", call("default")).await;
    }
    assert_eq!(waiting["error"]["code"], -32002, "{waiting}");
}
