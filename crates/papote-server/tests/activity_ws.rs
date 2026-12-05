//! Activity over the WebSocket: the topic `workspace/<slug>/activity` and `activity.list`.
//! Activities are recorded on the app's log directly, as the plugin host's sink and the proxy
//! do; the runner's side is tested in `papote-plugin-runner`.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Client, start_bare};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::activity::{Activity, ActivityInterface, ActivityOutcome, FileAccess};
use papote_core::plugin::names::PluginId;
use papote_plugin_host::Catalog;
use papote_store_sqlite::SqliteStore;
use serde_json::json;
use std::sync::Arc;

fn activity(plugin: &str, target: &str, outcome: ActivityOutcome) -> Activity {
    let mut a = Activity::one(
        WorkspaceSlug::parse("default").unwrap(),
        PluginId::parse(plugin).unwrap(),
        ActivityInterface::Filesystem,
        target.to_owned(),
        outcome,
        0,
        None,
    );
    a.access = Some(FileAccess::Read);
    a
}

#[tokio::test]
async fn the_topic_gives_a_snapshot_then_one_set_per_entry() {
    let server = start_bare(
        Arc::new(SqliteStore::open_in_memory().unwrap()),
        Catalog::default(),
    )
    .await;
    server
        .app
        .activity
        .record(activity("git", "C:\\p\\a", ActivityOutcome::Allowed));

    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let sub = c.resub("workspace/default/activity").await;
    assert_eq!(sub["topic"], "workspace/default/activity");
    let snapshot = &sub["snapshot"];
    assert_eq!(snapshot["capacity"], 1000);
    assert_eq!(snapshot["entries"].as_array().unwrap().len(), 1);
    let first = &snapshot["entries"][0];
    assert_eq!(first["number"], 1);
    assert_eq!(first["plugin"], "git");
    assert_eq!(first["interface"], "filesystem");
    assert_eq!(first["access"], "read");
    assert_eq!(first["count"], 1);
    assert!(first["at"].is_number());

    server
        .app
        .activity
        .record(activity("web", "C:\\p\\b", ActivityOutcome::Refused));
    let patch = c.patch().await;
    assert_eq!(patch["topic"], "workspace/default/activity");
    assert_eq!(patch["seq"], sub["seq"].as_u64().unwrap() + 1);
    let op = &patch["ops"][0];
    assert_eq!(op["op"], "set");
    assert_eq!(op["path"], json!(["entries", 1]));
    assert_eq!(op["value"]["number"], 2);
    assert_eq!(op["value"]["outcome"], "refused");
}

#[tokio::test]
async fn list_filters_by_plugin_and_outcome_newest_first() {
    let server = start_bare(
        Arc::new(SqliteStore::open_in_memory().unwrap()),
        Catalog::default(),
    )
    .await;
    let log = &server.app.activity;
    log.record(activity("git", "1", ActivityOutcome::Allowed));
    log.record(activity("web", "2", ActivityOutcome::Refused));
    log.record(activity("git", "3", ActivityOutcome::Refused));

    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let numbers = |reply: &serde_json::Value| -> Vec<u64> {
        reply["result"]["entries"]
            .as_array()
            .unwrap_or_else(|| panic!("{reply}"))
            .iter()
            .map(|e| e["number"].as_u64().unwrap())
            .collect()
    };
    let all = c
        .call("activity.list", json!({ "workspace": "default" }))
        .await;
    assert_eq!(numbers(&all), vec![3, 2, 1]);
    let git = c
        .call(
            "activity.list",
            json!({ "workspace": "default", "plugin": "git" }),
        )
        .await;
    assert_eq!(numbers(&git), vec![3, 1]);
    let refused = c
        .call(
            "activity.list",
            json!({ "workspace": "default", "outcome": "refused", "limit": 1 }),
        )
        .await;
    assert_eq!(numbers(&refused), vec![3]);
    let page = c
        .call(
            "activity.list",
            json!({ "workspace": "default", "before": 3 }),
        )
        .await;
    assert_eq!(numbers(&page), vec![2, 1]);
}

#[tokio::test]
async fn an_unknown_workspace_or_bad_params_are_refused() {
    let server = start_bare(
        Arc::new(SqliteStore::open_in_memory().unwrap()),
        Catalog::default(),
    )
    .await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let sub = c
        .call("sub", json!({ "topic": "workspace/nowhere/activity" }))
        .await;
    assert_eq!(sub["error"]["code"], -32001, "{sub}");
    assert_eq!(sub["error"]["data"]["reason"], "unknown-workspace");
    let list = c
        .call("activity.list", json!({ "workspace": "nowhere" }))
        .await;
    assert_eq!(list["error"]["code"], -32001, "{list}");
    let bad = c
        .call(
            "activity.list",
            json!({ "workspace": "default", "colour": "red" }),
        )
        .await;
    assert_eq!(bad["error"]["code"], -32602, "{bad}");
    let bad_outcome = c
        .call(
            "activity.list",
            json!({ "workspace": "default", "outcome": "maybe" }),
        )
        .await;
    assert_eq!(bad_outcome["error"]["code"], -32602, "{bad_outcome}");
}
