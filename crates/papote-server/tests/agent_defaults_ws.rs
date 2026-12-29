//! Settings › Agents over the socket: `settings.agents`, `settings.setAgentDefault` with its
//! refusals and its patch on the workspace topic, and `conversation.create` applying the
//! default; plus the display names `conversation.choices` gives.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::{Value, json};

#[tokio::test]
async fn choices_carry_display_names_falling_back_to_ids() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let r = c.call("conversation.choices", json!({})).await;
    let p = &r["result"]["providers"][0];
    assert_eq!(
        p["label"], "fake",
        "a provider without a label: its id; {r}"
    );
    assert_eq!(p["models"][0]["label"], "test-model");
    assert_eq!(p["models"][1]["label"], "fake-model");
}

#[tokio::test]
async fn a_default_is_listed_set_published_and_applied_to_new_conversations_only() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let before = c.create().await;

    let listed = c
        .call("settings.agents", json!({ "workspace": "default" }))
        .await;
    let rows = listed["result"]["agents"].as_array().unwrap();
    assert_eq!(rows.len(), 4, "Papote's own agents: {listed}");
    assert_eq!(
        (&rows[3]["name"], &rows[3]["label"]),
        (
            &json!("papote.workspace-configurator"),
            &json!("Workspace configurator")
        ),
        "{listed}"
    );
    assert_eq!(
        (&rows[2]["name"], &rows[2]["label"]),
        (&json!("papote.settings"), &json!("Settings")),
        "{listed}"
    );
    assert_eq!(
        rows[0],
        json!({
            "name": "assistant", "label": "Assistant", "default": null,
            "resolved": { "provider": "fake", "model": "test-model", "effort": null },
            "defaultUnavailable": false
        }),
        "{listed}"
    );
    assert_eq!(
        (&rows[1]["name"], &rows[1]["label"], &rows[1]["default"]),
        (
            &json!("papote.agent-writer"),
            &json!("Agent writer"),
            &json!(null)
        ),
        "{listed}"
    );

    let snap = c.resub("workspace/default").await;
    assert_eq!(snap["snapshot"]["agentDefaults"], json!({}), "{snap}");
    let d = json!({ "provider": "fake", "model": "fake-small", "effort": "max" });
    let set = c
        .call(
            "settings.setAgentDefault",
            json!({ "workspace": "default", "agent": "assistant", "default": d }),
        )
        .await;
    assert_eq!(set["result"]["default"], d, "{set}");
    assert_eq!(set["result"]["resolved"]["model"], "fake-small");
    let p = c.patch().await;
    assert_eq!(p["topic"], "workspace/default");
    assert_eq!(p["ops"][0]["path"], json!(["agentDefaults", "assistant"]));
    assert_eq!(p["ops"][0]["value"], d);

    let created = c
        .call("conversation.create", json!({ "workspace": "default" }))
        .await;
    let conv = &created["result"]["conversation"];
    assert_eq!(
        (conv["model"].clone(), conv["effort"].clone()),
        (json!("fake-small"), json!("max"))
    );
    let own = c
        .call(
            "conversation.create",
            json!({ "workspace": "default", "choice": { "effort": "low" } }),
        )
        .await;
    assert_eq!(own["result"]["conversation"]["effort"], "low", "{own}");
    let home = c.call("conversation.create", json!({})).await;
    assert_eq!(
        home["result"]["conversation"]["model"], "test-model",
        "{home}"
    );

    let snap = c.resub(&format!("conversation/{before}")).await;
    assert_eq!(snap["snapshot"]["conversation"]["model"], "test-model");

    let cleared = c
        .call(
            "settings.setAgentDefault",
            json!({ "workspace": "default", "agent": "assistant", "default": null }),
        )
        .await;
    assert_eq!(cleared["result"]["default"], Value::Null, "{cleared}");
    assert_eq!(cleared["result"]["resolved"]["model"], "test-model");
}

#[tokio::test]
async fn unknown_values_are_refused_with_what_is_available() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let set = |default: Value| json!({ "workspace": "default", "agent": "assistant", "default": default });
    let r = c
        .call(
            "settings.setAgentDefault",
            set(json!({ "provider": "openai" })),
        )
        .await;
    assert_eq!(r["error"]["code"], -32602, "{r}");
    let m = r["error"]["message"].as_str().unwrap();
    assert!(
        m.contains("\"openai\" is not configured; configured: fake"),
        "{m}"
    );
    let r = c
        .call(
            "settings.setAgentDefault",
            set(json!({ "provider": "fake", "model": "gpt-9" })),
        )
        .await;
    let m = r["error"]["message"].as_str().unwrap();
    assert!(m.contains("test-model, fake-model, fake-small"), "{m}");
    let r = c
        .call(
            "settings.setAgentDefault",
            json!({ "workspace": "default", "agent": "git.engineer", "default": { "effort": "low" } }),
        )
        .await;
    assert_eq!(r["error"]["code"], -32602, "{r}");
    let r = c
        .call(
            "settings.setAgentDefault",
            json!({ "workspace": "default", "agent": "assistant" }),
        )
        .await;
    assert_eq!(r["error"]["code"], -32602, "`default` is required: {r}");
    let r = c
        .call("settings.agents", json!({ "workspace": "nope" }))
        .await;
    assert_eq!(r["error"]["code"], -32001, "{r}");
}
