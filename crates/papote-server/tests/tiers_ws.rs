//! The tier mapping over the socket (wiki: Providers › Tiers): `providers.tiers` and
//! `providers.setTier`, with their refusals (`-32602`, nothing saved), and an agent file asking
//! for a tier (`model: sonnet`) running the mapped model, flagged on Settings › Agents while
//! nothing is mapped. The test provider's models carry no family name, so it starts unmapped.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::{Value, json};

const SUMMARISER: &str = "---
name: summariser
description: Summarises.
model: sonnet
---
Summarise.
";

#[tokio::test]
async fn tiers_are_listed_mapped_refused_and_applied_to_an_agent_file() {
    let work = tempfile::tempdir().unwrap();
    let agents = work.path().join(".papote").join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(agents.join("summariser.md"), SUMMARISER).unwrap();

    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let folder = work.path().to_string_lossy().into_owned();
    let set = json!({ "workspace": "default", "settings": { "folder": folder } });
    assert!(c.call("settings.set", set).await.get("error").is_none());

    let listed = c.call("providers.tiers", Value::Null).await;
    let fake = &listed["result"]["providers"][0];
    assert_eq!(fake["provider"], "fake", "{listed}");
    assert_eq!(fake["noneMapped"], true, "{listed}");
    assert_eq!(
        fake["tiers"][1],
        json!({ "tier": "balanced", "model": null, "saved": null, "suggested": null,
                "standsIn": null })
    );

    // Unmapped: the file's tier is skipped (the launch default runs) and the page is told.
    let row = summariser_row(&mut c).await;
    assert_eq!(row["resolved"]["model"], "test-model", "{row}");
    assert_eq!(
        row["tier"],
        json!({ "asked": "balanced", "provider": "fake", "used": null })
    );

    for (params, says) in [
        (
            json!({ "provider": "fake", "tier": "fast", "model": "gone" }),
            "no model",
        ),
        (
            json!({ "provider": "openai", "tier": "fast", "model": "gpt" }),
            "not available",
        ),
    ] {
        let refused = c.call("providers.setTier", params).await;
        assert_eq!(refused["error"]["code"], -32602, "{refused}");
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(message.contains(says), "{message}");
    }
    let bad = c
        .call(
            "providers.setTier",
            json!({ "provider": "fake", "tier": "opus", "model": null }),
        )
        .await;
    assert_eq!(bad["error"]["code"], -32602, "{bad}");

    // Fast mapped: balanced, unmapped, has fast stand in, for the page and for the agent.
    let mapped = c
        .call(
            "providers.setTier",
            json!({ "provider": "fake", "tier": "fast", "model": "fake-small" }),
        )
        .await;
    let fake = &mapped["result"]["providers"][0];
    assert_eq!(fake["noneMapped"], false, "{mapped}");
    assert_eq!(fake["tiers"][0]["model"], "fake-small", "{mapped}");
    assert_eq!(fake["tiers"][0]["saved"], "fake-small", "{mapped}");
    assert_eq!(fake["tiers"][1]["standsIn"], "fast", "{mapped}");
    assert_eq!(
        c.call("providers.tiers", json!({})).await["result"],
        mapped["result"]
    );
    let row = summariser_row(&mut c).await;
    assert_eq!(row["resolved"]["model"], "fake-small", "{row}");
    assert_eq!(row["tier"]["used"], "fast", "{row}");
    let created = c
        .call(
            "conversation.create",
            json!({ "workspace": "default", "choice": { "agent": "summariser" } }),
        )
        .await;
    assert_eq!(
        created["result"]["conversation"]["model"], "fake-small",
        "{created}"
    );

    // Cleared: Papote's default (none here) applies again.
    let cleared = c
        .call(
            "providers.setTier",
            json!({ "provider": "fake", "tier": "fast", "model": null }),
        )
        .await;
    assert_eq!(cleared["result"]["providers"][0]["noneMapped"], true);
}

async fn summariser_row(c: &mut Client) -> Value {
    let rows = c
        .call("settings.agents", json!({ "workspace": "default" }))
        .await;
    rows["result"]["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "summariser")
        .cloned()
        .unwrap_or_else(|| panic!("no summariser: {rows}"))
}
