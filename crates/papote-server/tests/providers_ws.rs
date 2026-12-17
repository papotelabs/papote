//! Settings › Providers & models over the socket: `providers.list`, `providers.detect` and
//! `providers.setDefault`, with its refusals (`-32602`, nothing saved). The server's set is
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
        ["demo", "anthropic", "claude-code", "openai"],
        "{listed}"
    );
    assert_eq!(view["providers"][1]["state"], "not-configured");
    assert_eq!(view["providers"][2]["detail"], "not found");
    assert_eq!(
        view["providers"][3]["detail"],
        "OPENAI_API_KEY is not set and no key is saved"
    );
    assert_eq!(view["providers"][3]["problem"], "no-key");
    assert_eq!(
        view["providers"][3]["key"],
        json!({ "variable": "OPENAI_API_KEY", "variableSet": false, "saved": false })
    );
    assert!(view["detectedAt"].is_number());
    assert_eq!(view["forcedBy"], Value::Null);
    assert_eq!(view["savedDefault"], Value::Null);

    let detected = c.call("providers.detect", json!({})).await;
    assert_eq!(ids(&detected["result"]), ids(view), "{detected}");

    for (provider, says) in [
        (json!("mistral"), "unknown provider"),
        (json!("anthropic"), "not available"),
        (json!("openai"), "not available"),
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

    // This server has no secret store: a key is refused, and never echoed.
    for params in [
        json!({ "provider": "openai", "key": "sk-ws-test" }),
        json!({ "provider": "openai", "key": "sk-ws-test", "x": 1 }),
        json!({ "provider": "claude-code", "key": null }),
    ] {
        let refused = c.call("providers.setKey", params).await;
        assert_eq!(refused["error"]["code"], -32602, "{refused}");
        assert!(!refused.to_string().contains("sk-ws-test"), "{refused}");
    }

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
