//! A view's request to start conversations over the socket: `conversation.startPrepare` keeps a
//! checked list under a token and starts nothing; `conversation.start` starts exactly that list,
//! running at once, marked as the plugin's, once; `conversation.startCancel` drops the token.
//! Refusals and starts are logged in Activity, never with the token.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use serde_json::{Value, json};

/// A plugin `ci` ("CI Watch"), no backend, added to `default`.
fn ci_catalog(dir: &std::path::Path) -> Catalog {
    let folder = dir.join("ci");
    std::fs::create_dir_all(&folder).unwrap();
    let manifest = json!({ "id": "ci", "name": "CI Watch", "version": "0.1.0", "api": 1 });
    std::fs::write(folder.join("plugin.json"), manifest.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.to_path_buf()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

fn prepare_params(plugin: &str, list: Value) -> Value {
    json!({ "workspace": "default", "plugin": plugin, "conversations": list })
}

fn go(plugin: &str, token: &Value) -> Value {
    json!({ "workspace": "default", "plugin": plugin, "token": token })
}

fn two() -> Value {
    json!([
        { "agent": "assistant", "task": "Fix CI\nThe lint job fails." },
        { "agent": "assistant", "task": "Merge PR 12", "title": "Merge it" }
    ])
}

#[tokio::test]
async fn a_prepare_starts_nothing_and_a_go_ahead_starts_exactly_the_list_once() {
    let tmp = tempfile::tempdir().unwrap();
    let (port, provider) = start_with(ci_catalog(tmp.path())).await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    let prepared = c
        .call("conversation.startPrepare", prepare_params("ci", two()))
        .await;
    let token = prepared["result"]["token"].clone();
    assert!(token.is_string(), "{prepared}");
    assert_eq!(
        prepared["result"]["conversations"],
        json!([
            { "agent": "assistant", "title": "Fix CI", "task": "Fix CI\nThe lint job fails." },
            { "agent": "assistant", "title": "Merge it", "task": "Merge PR 12" }
        ])
    );
    let listed = c.call("sub", json!({ "topic": "workspace/default" })).await;
    assert_eq!(
        listed["result"]["snapshot"]["conversations"],
        json!({}),
        "nothing was made: {listed}"
    );
    assert!(provider.requests().is_empty(), "nothing was sent");

    provider.push_text("Done one.");
    provider.push_text("Done two.");
    let started = c.call("conversation.start", go("ci", &token)).await;
    let items = started["result"]["started"]
        .as_array()
        .unwrap_or_else(|| panic!("{started}"));
    let titles: Vec<&str> = items.iter().map(|i| i["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["Fix CI", "Merge it"]);

    for (item, task) in items
        .iter()
        .zip(["Fix CI\nThe lint job fails.", "Merge PR 12"])
    {
        let id = item["id"].as_str().unwrap().to_owned();
        c.wait_until_let_go(&id).await;
        let snap = c.resub(&format!("conversation/{id}")).await;
        let conv = &snap["snapshot"]["conversation"];
        assert_eq!(conv["agent"], "assistant");
        assert_eq!(conv["proposedBy"], "ci", "marked as the plugin's");
        assert!(
            conv.get("nextMessage").is_none(),
            "the task was sent: {conv}"
        );
        assert_eq!(conv["state"], "your-turn", "it ran: {conv}");
        let messages = snap["snapshot"]["messages"].to_string();
        assert!(messages.contains(&task.replace('\n', "\\n")), "{messages}");
    }
    assert_eq!(provider.requests().len(), 2, "each ran its turn");

    // The token is spent.
    let again = c.call("conversation.start", go("ci", &token)).await;
    assert_eq!(again["error"]["code"], -32001, "{again}");
    assert_eq!(provider.requests().len(), 2);

    let logged = c
        .call("activity.list", json!({ "workspace": "default" }))
        .await
        .to_string();
    assert!(logged.contains("started for assistant: Fix CI"), "{logged}");
    assert!(
        logged.contains("started for assistant: Merge it"),
        "{logged}"
    );
    assert!(!logged.contains(token.as_str().unwrap()), "never the token");
}

#[tokio::test]
async fn a_token_that_was_not_issued_or_is_another_plugins_or_cancelled_starts_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (port, provider) = start_with(ci_catalog(tmp.path())).await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    let refused = c
        .call("conversation.start", go("ci", &json!("st_nope")))
        .await;
    assert_eq!(refused["error"]["code"], -32001, "{refused}");
    assert!(
        !refused.to_string().contains("st_nope"),
        "never the token: {refused}"
    );

    // Another plugin's: refused whoever holds it (the check is on the plugin named).
    let prepared = c
        .call("conversation.startPrepare", prepare_params("ci", two()))
        .await;
    let token = prepared["result"]["token"].clone();
    let refused = c.call("conversation.start", go("stranger", &token)).await;
    assert_eq!(refused["error"]["code"], -32001, "{refused}");
    let spent = c.call("conversation.start", go("ci", &token)).await;
    assert_eq!(spent["error"]["code"], -32001, "{spent}");

    // Cancelled: nothing starts.
    let prepared = c
        .call("conversation.startPrepare", prepare_params("ci", two()))
        .await;
    let token = prepared["result"]["token"].clone();
    let cancelled = c.call("conversation.startCancel", go("ci", &token)).await;
    assert_eq!(cancelled["result"], json!({}), "{cancelled}");
    let refused = c.call("conversation.start", go("ci", &token)).await;
    assert_eq!(refused["error"]["code"], -32001, "{refused}");

    // Another workspace.
    let prepared = c
        .call("conversation.startPrepare", prepare_params("ci", two()))
        .await;
    let other =
        json!({ "workspace": "other", "plugin": "ci", "token": prepared["result"]["token"] });
    let refused = c.call("conversation.start", other).await;
    assert!(refused["error"].is_object(), "{refused}");

    let listed = c.call("sub", json!({ "topic": "workspace/default" })).await;
    assert_eq!(listed["result"]["snapshot"]["conversations"], json!({}));
    assert!(provider.requests().is_empty(), "nothing was sent");
}

#[tokio::test]
async fn one_plugin_cannot_keep_more_than_a_few_lists_waiting() {
    let tmp = tempfile::tempdir().unwrap();
    let (port, _provider) = start_with(ci_catalog(tmp.path())).await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let mut token = Value::Null;
    for _ in 0..4 {
        let prepared = c
            .call("conversation.startPrepare", prepare_params("ci", two()))
            .await;
        token = prepared["result"]["token"].clone();
        assert!(token.is_string(), "{prepared}");
    }
    let refused = c
        .call("conversation.startPrepare", prepare_params("ci", two()))
        .await;
    assert_eq!(refused["error"]["code"], -32001, "{refused}");
    // Answering one frees a place.
    c.call("conversation.startCancel", go("ci", &token)).await;
    let again = c
        .call("conversation.startPrepare", prepare_params("ci", two()))
        .await;
    assert!(again["result"]["token"].is_string(), "{again}");
}

#[tokio::test]
async fn a_list_with_one_invalid_entry_is_refused_whole_and_ten_a_minute_are_shared() {
    let tmp = tempfile::tempdir().unwrap();
    let (port, provider) = start_with(ci_catalog(tmp.path())).await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    let c_params = |list: Value| prepare_params("ci", list);
    let bad = |extra: Value| c_params(json!([{ "agent": "assistant", "task": "ok" }, extra]));
    for (entry, code) in [
        (json!({ "agent": "nobody", "task": "t" }), -32602),
        (json!({ "agent": "assistant", "task": " " }), -32602),
        (
            json!({ "agent": "assistant", "task": "t", "title": "x".repeat(121) }),
            -32602,
        ),
        (
            json!({ "agent": "assistant", "task": "x".repeat(20_001) }),
            -32602,
        ),
    ] {
        let refused = c.call("conversation.startPrepare", bad(entry)).await;
        assert_eq!(refused["error"]["code"], code, "{refused}");
        assert!(
            refused["error"]["message"]
                .as_str()
                .unwrap()
                .contains("conversations[1]")
        );
    }
    for list in [
        json!([]),
        Value::Array(vec![json!({ "agent": "assistant", "task": "t" }); 11]),
    ] {
        let refused = c.call("conversation.startPrepare", c_params(list)).await;
        assert_eq!(refused["error"]["code"], -32602, "{refused}");
    }
    let stranger = c
        .call(
            "conversation.startPrepare",
            prepare_params("stranger", two()),
        )
        .await;
    assert_eq!(stranger["error"]["code"], -32001, "{stranger}");

    // Ten start; the eleventh conversation, proposed or started, is over the limit.
    for _ in 0..10 {
        provider.push_text("Done.");
    }
    let ten = Value::Array(vec![json!({ "agent": "assistant", "task": "t" }); 10]);
    let prepared = c.call("conversation.startPrepare", c_params(ten)).await;
    let token = prepared["result"]["token"].clone();
    let started = c.call("conversation.start", go("ci", &token)).await;
    assert_eq!(
        started["result"]["started"].as_array().unwrap().len(),
        10,
        "{started}"
    );
    let propose =
        json!({ "workspace": "default", "plugin": "ci", "agent": "assistant", "task": "t" });
    let refused = c.call("conversation.propose", propose).await;
    assert_eq!(refused["error"]["code"], -32001, "{refused}");
    let one = json!([{ "agent": "assistant", "task": "t" }]);
    let prepared = c.call("conversation.startPrepare", c_params(one)).await;
    let refused = c
        .call("conversation.start", go("ci", &prepared["result"]["token"]))
        .await;
    assert_eq!(refused["error"]["code"], -32001, "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .starts_with("rate limited")
    );
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("confirm again")
    );

    let logged = c
        .call("activity.list", json!({ "workspace": "default" }))
        .await
        .to_string();
    assert!(logged.contains("rate limited"), "{logged}");
}
