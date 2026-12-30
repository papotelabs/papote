//! Activity kept in SQLite, over the WebSocket: a restart resumes numbering and the topic's
//! window, `activity.list` pages past the window, and retention is a workspace setting
//! (`settings.set` with `activityKeepDays` / `activityMaxEntries`) applied at once.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Client, start_bare};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use papote_core::plugin::names::PluginId;
use papote_plugin_host::Catalog;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::sync::Arc;

fn activity(n: usize) -> Activity {
    Activity::one(
        WorkspaceSlug::parse("default").unwrap(),
        PluginId::parse("git").unwrap(),
        ActivityInterface::Http,
        format!("https://example.org:443/{n}"),
        ActivityOutcome::Allowed,
        0,
        None,
    )
}

fn numbers(reply: &Value) -> Vec<u64> {
    reply["result"]["entries"]
        .as_array()
        .unwrap_or_else(|| panic!("{reply}"))
        .iter()
        .map(|e| e["number"].as_u64().unwrap())
        .collect()
}

#[tokio::test]
async fn a_restart_keeps_the_log_and_numbering_continues() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papote.db");
    {
        let server = start_bare(
            Arc::new(SqliteStore::open(&path).unwrap()),
            Catalog::default(),
        )
        .await;
        for n in 1..=3 {
            server.app.activity.record(activity(n));
        }
        server.app.activity_writer.flush().await.unwrap();
        server.accept.abort();
    }

    let server = start_bare(
        Arc::new(SqliteStore::open(&path).unwrap()),
        Catalog::default(),
    )
    .await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let sub = c.resub("workspace/default/activity").await;
    let window: Vec<u64> = sub["snapshot"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["number"].as_u64().unwrap())
        .collect();
    assert_eq!(window, vec![1, 2, 3], "the window is seeded from the store");
    assert_eq!(sub["snapshot"]["capacity"], 1000);

    let next = server.app.activity.record(activity(4));
    assert_eq!(next.number, 4);
    let patch = c.patch().await;
    assert_eq!(patch["ops"][0]["path"], json!(["entries", 3]));
    // Listed before the timer writes it: `activity.list` flushes first.
    let all = c
        .call("activity.list", json!({ "workspace": "default" }))
        .await;
    assert_eq!(numbers(&all), vec![4, 3, 2, 1]);
}

#[tokio::test]
async fn list_pages_past_the_window() {
    let server = start_bare(
        Arc::new(SqliteStore::open_in_memory().unwrap()),
        Catalog::default(),
    )
    .await;
    for n in 1..=1_005 {
        server.app.activity.record(activity(n));
    }
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let first = c
        .call("activity.list", json!({ "workspace": "default" }))
        .await;
    let first = numbers(&first);
    assert_eq!(first.len(), 1_000);
    assert_eq!((first[0], first[999]), (1_005, 6));
    let next = c
        .call(
            "activity.list",
            json!({ "workspace": "default", "before": 6 }),
        )
        .await;
    assert_eq!(numbers(&next), vec![5, 4, 3, 2, 1]);
}

#[tokio::test]
async fn retention_is_a_validated_setting_applied_at_once() {
    let server = start_bare(
        Arc::new(SqliteStore::open_in_memory().unwrap()),
        Catalog::default(),
    )
    .await;
    for n in 1..=1_003 {
        server.app.activity.record(activity(n));
    }
    server.app.activity_writer.flush().await.unwrap();
    let mut c = Client::connect(server.port).await;
    c.hello().await;

    let ws = c.resub("workspace/default").await;
    let settings = &ws["snapshot"]["workspace"]["settings"];
    assert_eq!(settings["activityKeepDays"], 30, "{ws}");
    assert_eq!(settings["activityMaxEntries"], 10_000);

    for bad in [
        json!({ "activityKeepDays": 0 }),
        json!({ "activityMaxEntries": 999 }),
        json!({ "activityKeepDays": "30" }),
    ] {
        let reply = c
            .call(
                "settings.set",
                json!({ "workspace": "default", "settings": bad }),
            )
            .await;
        assert_eq!(reply["error"]["code"], -32602, "{reply}");
    }

    let reply = c
        .call(
            "settings.set",
            json!({ "workspace": "default", "settings": { "activityMaxEntries": 1000 } }),
        )
        .await;
    assert_eq!(reply["result"]["activityMaxEntries"], 1000, "{reply}");
    // The person's change is itself an entry (`user.setting`, number 1004), so the 1000 kept
    // are 5 to 1004.
    let oldest = c
        .call(
            "activity.list",
            json!({ "workspace": "default", "before": 5 }),
        )
        .await;
    assert!(numbers(&oldest).is_empty(), "1 to 4 are gone: {oldest}");
    let kept = c
        .call(
            "activity.list",
            json!({ "workspace": "default", "before": 7, "limit": 10 }),
        )
        .await;
    assert_eq!(numbers(&kept), vec![6, 5]);
}
