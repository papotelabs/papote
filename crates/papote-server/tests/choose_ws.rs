//! A conversation's agent, provider, model and effort over the socket: `conversation.choices`,
//! `conversation.create` with a `choice`, and `conversation.choose` with its refusals.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::{Value, json};

#[tokio::test]
async fn choices_list_the_assistant_and_the_providers_with_their_models() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let r = c.call("conversation.choices", json!({})).await;
    let o = &r["result"];
    assert_eq!(
        o["agents"],
        json!([{ "name": "assistant", "label": "Assistant" }]),
        "{r}"
    );
    assert_eq!(o["providers"][0]["id"], "fake");
    assert_eq!(o["providers"][0]["defaultModel"], "test-model");
    let models = o["providers"][0]["models"].as_array().unwrap();
    let ids: Vec<_> = models.iter().map(|m| m["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["test-model", "fake-model", "fake-small"]);
    assert_eq!(models[1]["takesEffort"], true);
    assert_eq!(models[2]["takesEffort"], false);
    assert!(o.get("tiers").is_none(), "no tiers until they are built");
}

#[tokio::test]
async fn create_with_a_choice_then_change_it_and_every_view_follows() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let created = c
        .call(
            "conversation.create",
            json!({ "workspace": "default", "choice": { "model": "fake-model", "effort": "high" } }),
        )
        .await;
    let conv = &created["result"]["conversation"];
    assert_eq!(conv["agent"], "assistant", "{created}");
    assert_eq!(conv["provider"], "fake");
    assert_eq!(conv["model"], "fake-model");
    assert_eq!(conv["effort"], "high");
    let id = conv["id"].as_str().unwrap().to_owned();

    let topic = format!("conversation/{id}");
    c.resub(&topic).await;
    let chose = c
        .call(
            "conversation.choose",
            json!({ "conversation": id, "choice": { "model": "fake-small" } }),
        )
        .await;
    assert_eq!(
        chose["result"]["conversation"]["model"], "fake-small",
        "{chose}"
    );
    assert_eq!(chose["result"]["effortIgnored"], true);
    assert_eq!(chose["result"]["nextTurn"], json!([]), "no turn runs");
    let p = c.patch().await;
    assert_eq!(p["ops"][0]["path"], json!(["conversation"]));
    assert_eq!(p["ops"][0]["value"]["model"], "fake-small");
    assert_eq!(p["topic"], topic);

    let back = c
        .call(
            "conversation.choose",
            json!({ "conversation": id, "choice": { "model": "fake-model", "effort": null } }),
        )
        .await;
    assert_eq!(
        back["result"]["conversation"]["effort"],
        Value::Null,
        "{back}"
    );
    assert_eq!(back["result"]["effortIgnored"], false);
    let p = c.patch().await;
    assert_eq!(p["ops"][0]["value"]["effort"], Value::Null);
    let mut seq = p["seq"].as_u64().unwrap();

    provider.push_text("Hi.");
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Hello" }),
    )
    .await;
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;
    let sent = &provider.requests()[0];
    assert_eq!((sent.model.as_str(), sent.effort), ("fake-model", None));
}

#[tokio::test]
async fn unknown_values_are_refused_with_what_is_available() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = c.create().await;
    let refused = c
        .call(
            "conversation.choose",
            json!({ "conversation": id, "choice": { "provider": "openai" } }),
        )
        .await;
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("\"openai\" is not configured; configured: fake"),
        "{message}"
    );
    let bad_effort = c
        .call(
            "conversation.choose",
            json!({ "conversation": id, "choice": { "effort": "xhigh" } }),
        )
        .await;
    assert_eq!(bad_effort["error"]["code"], -32602);
    let at_create = c
        .call(
            "conversation.create",
            json!({ "choice": { "model": "gpt-9" } }),
        )
        .await;
    assert_eq!(at_create["error"]["code"], -32602, "{at_create}");
}

#[tokio::test]
async fn own_working_folder_is_asked_at_create_and_counts_only_with_a_filler() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    // No plugin fills `conversation.workingFolder` here: nothing to make, whatever is asked.
    for params in [
        json!({ "workspace": "default" }),
        json!({ "workspace": "default", "ownWorkingFolder": true }),
        json!({ "workspace": "default", "ownWorkingFolder": false }),
    ] {
        let created = c.call("conversation.create", params).await;
        let conv = &created["result"]["conversation"];
        assert!(conv["id"].is_string(), "{created}");
        assert!(conv.get("ownWorkingFolder").is_none(), "{created}");
        assert!(conv.get("workingFolder").is_none(), "{created}");
    }
    let bad = c
        .call("conversation.create", json!({ "ownWorkingFolder": "yes" }))
        .await;
    assert_eq!(bad["error"]["code"], -32602, "{bad}");

    // The workspace setting: off by default, changed with `settings.set`.
    let default = c
        .call(
            "settings.set",
            json!({ "workspace": "default", "settings": { "maxCostPerTurn": 2.0 } }),
        )
        .await;
    assert_eq!(
        default["result"]["ownWorkingFolderByDefault"], false,
        "{default}"
    );
    let set = c
        .call(
            "settings.set",
            json!({ "workspace": "default", "settings": { "ownWorkingFolderByDefault": true } }),
        )
        .await;
    assert_eq!(set["result"]["ownWorkingFolderByDefault"], true, "{set}");
    let back = c
        .call(
            "settings.set",
            json!({ "workspace": "default", "settings": { "maxCostPerTurn": 3.0 } }),
        )
        .await;
    assert_eq!(back["result"]["ownWorkingFolderByDefault"], true, "{back}");
    let not_bool = c
        .call(
            "settings.set",
            json!({ "workspace": "default", "settings": { "ownWorkingFolderByDefault": 1 } }),
        )
        .await;
    assert_eq!(not_bool["error"]["code"], -32602, "{not_bool}");
}
