//! Settings › Providers & models over the socket: `providers.list`, `providers.detect` and
//! `providers.setDefault`, with its refusals (`-32602`, nothing saved), and `providers.changed`
//! told to every window after each change. The server's set is
//! fixed here ([`papote_server::provider_admin::ProviderAdmin::fixed`]): Detect finds nothing.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::{Value, json};

fn ids(view: &Value) -> Vec<&str> {
    view["providers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn the_list_detect_and_refused_defaults() {
    let (port, _provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    let listed = c.call("providers.list", Value::Null).await;
    let view = &listed["result"];
    // Nothing found: the demo is the default the page names (the engine's set stays fixed).
    assert_eq!(
        ids(view),
        [
            "demo",
            "anthropic",
            "claude-code",
            "codex",
            "gemini-cli",
            "openai",
            "mistral",
            "mammouth",
            "ollama"
        ],
        "{listed}"
    );
    assert_eq!(view["providers"][1]["state"], "not-configured");
    assert_eq!(view["providers"][2]["detail"], "not found");
    assert_eq!(view["providers"][3]["state"], "not-configured");
    assert_eq!(view["providers"][3]["problem"], "not-found");
    for keyed in [5, 6, 7] {
        assert_eq!(view["providers"][keyed]["state"], "not-configured");
        assert_eq!(view["providers"][keyed]["problem"], "no-key");
    }
    // Ollama did not answer: listed as unavailable, in plain words, not as an error.
    assert_eq!(view["providers"][8]["state"], "not-configured");
    assert_eq!(view["providers"][8]["problem"], "not-found");
    assert!(
        view["providers"][8]["detail"]
            .as_str()
            .unwrap()
            .contains("not running")
    );
    assert!(view["detectedAt"].is_number());
    assert_eq!(view["forcedBy"], Value::Null);
    assert_eq!(view["savedDefault"], Value::Null);

    let detected = c.call("providers.detect", json!({})).await;
    assert_eq!(ids(&detected["result"]), ids(view), "{detected}");

    for (provider, says) in [
        (json!("llama"), "unknown provider"),
        (json!("ollama"), "not available"),
        (json!("openai"), "not available"),
        (json!("anthropic"), "not available"),
        (json!("mistral"), "not available"),
    ] {
        let refused = c
            .call("providers.setDefault", json!({ "provider": provider }))
            .await;
        assert_eq!(refused["error"]["code"], -32602, "{refused}");
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(message.contains(says), "{message}");
    }
    let bad = c
        .call("providers.setDefault", json!({ "provider": 1, "x": 2 }))
        .await;
    assert_eq!(bad["error"]["code"], -32602, "{bad}");

    let automatic = c
        .call("providers.setDefault", json!({ "provider": null }))
        .await;
    assert_eq!(
        automatic["result"]["savedDefault"],
        Value::Null,
        "{automatic}"
    );
    let choices = c.call("conversation.choices", json!({})).await;
    assert_eq!(
        choices["result"]["providers"][0]["id"], "fake",
        "the fixed set is kept: {choices}"
    );
}

#[tokio::test]
async fn every_window_is_told_the_new_list_after_a_detect_or_a_default() {
    let (port, _provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let mut other = Client::connect(port).await;
    other.hello().await;

    let detected = c.call("providers.detect", json!({})).await;
    let told = other.notification("providers.changed").await;
    assert_eq!(told["params"], detected["result"], "{told}");
    assert_eq!(
        c.notification("providers.changed").await["params"],
        detected["result"]
    );

    let automatic = c
        .call("providers.setDefault", json!({ "provider": null }))
        .await;
    let told = other.notification("providers.changed").await;
    assert_eq!(told["params"], automatic["result"], "{told}");
    // A refused change tells no one: the next notification is the next change's.
    let refused = c
        .call("providers.setDefault", json!({ "provider": "llama" }))
        .await;
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    let again = c.call("providers.detect", json!({})).await;
    let told = other.notification("providers.changed").await;
    assert_eq!(told["params"], again["result"], "{told}");
}
