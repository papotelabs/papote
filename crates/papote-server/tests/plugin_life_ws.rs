//! Over the WebSocket: **Detect again** (`plugin.detectPrograms`) and the checks it records,
//! shown by `plugin.addPlan` and `plugin.details` with a workspace; the open views
//! (`plugin.viewOpened`, `plugin.viewClosed`); the idle stop's setting (`pluginIdleMinutes`);
//! and the usage totals of Activity (`activity.usage`).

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

fn error_code(reply: &Value) -> i64 {
    reply["error"]["code"]
        .as_i64()
        .unwrap_or_else(|| panic!("{reply}"))
}

/// A catalog with `tools`, a plugin without a backend that needs a program no machine has.
fn tools_catalog(dir: &std::path::Path) -> Catalog {
    let plugin = dir.join("tools");
    std::fs::create_dir_all(&plugin).unwrap();
    let manifest = json!({ "id": "tools", "name": "Tools", "version": "1.0.0", "api": 1,
        "permissions": { "programs": { "always": ["papote-no-such-program>=2.40"] } } });
    std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.to_owned()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

#[tokio::test]
async fn detect_again_records_and_shows_the_programs() {
    let dir = tempfile::tempdir().unwrap();
    let server = start_bare(
        Arc::new(SqliteStore::open_in_memory().unwrap()),
        tools_catalog(dir.path()),
    )
    .await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let ws = json!({ "workspace": "default", "plugin": "tools" });

    // Not added yet.
    let refused = c.call("plugin.detectPrograms", ws.clone()).await;
    assert_eq!(error_code(&refused), -32001, "{refused}");

    let plan = c.call("plugin.addPlan", ws.clone()).await;
    let plan = plan["result"]["plan"].clone();
    let checks = &plan["plugins"][0]["programChecks"];
    assert_eq!(
        checks,
        &json!([{ "name": "papote-no-such-program", "requires": ">=2.40", "state": "missing" }])
    );
    let added = c
        .call(
            "plugin.add",
            json!({ "workspace": "default", "plugin": "tools", "plan": plan }),
        )
        .await;
    assert!(added.get("error").is_none(), "{added}");

    let detected = c.call("plugin.detectPrograms", ws.clone()).await;
    assert_eq!(detected["result"]["programs"], *checks, "{detected}");

    let details = c.call("plugin.details", ws.clone()).await;
    assert_eq!(details["result"]["details"]["programChecks"], *checks);
    let instance = c.call("plugin.details", json!({ "plugin": "tools" })).await;
    assert_eq!(
        instance["result"]["details"]["programChecks"],
        json!([]),
        "without a workspace: none"
    );
}

#[tokio::test]
async fn views_open_and_close_and_the_idle_setting_is_checked() {
    let server = start_bare(
        Arc::new(SqliteStore::open_in_memory().unwrap()),
        Catalog::default(),
    )
    .await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let view = json!({ "workspace": "default", "plugin": "demo" });
    assert_eq!(
        c.call("plugin.viewOpened", view.clone()).await["result"],
        json!({})
    );
    assert_eq!(
        c.call("plugin.viewClosed", view.clone()).await["result"],
        json!({})
    );
    // A close matching nothing changes nothing.
    assert_eq!(c.call("plugin.viewClosed", view).await["result"], json!({}));
    let unknown = c
        .call(
            "plugin.viewOpened",
            json!({ "workspace": "nope", "plugin": "demo" }),
        )
        .await;
    assert_eq!(error_code(&unknown), -32001);

    let set = |m: u32| json!({ "workspace": "default", "settings": { "pluginIdleMinutes": m } });
    let ok = c.call("settings.set", set(0)).await;
    assert_eq!(ok["result"]["pluginIdleMinutes"], 0, "{ok}");
    let bad = c.call("settings.set", set(1_441)).await;
    assert_eq!(error_code(&bad), -32602, "{bad}");
}

#[tokio::test]
async fn usage_totals_come_from_the_log() {
    let server = start_bare(
        Arc::new(SqliteStore::open_in_memory().unwrap()),
        Catalog::default(),
    )
    .await;
    let use_of = |interface, outcome, bytes| {
        Activity::one(
            WorkspaceSlug::parse("default").unwrap(),
            PluginId::parse("git").unwrap(),
            interface,
            "t".into(),
            outcome,
            bytes,
            None,
        )
    };
    server.app.activity.record(use_of(
        ActivityInterface::Http,
        ActivityOutcome::Allowed,
        10,
    ));
    server.app.activity.record(use_of(
        ActivityInterface::Proxy,
        ActivityOutcome::Allowed,
        500,
    ));
    server
        .app
        .activity
        .record(use_of(ActivityInterface::Http, ActivityOutcome::Refused, 0));
    let mut c = Client::connect(server.port).await;
    c.hello().await;

    // Not written yet: `activity.usage` writes what is queued first.
    let reply = c
        .call(
            "activity.usage",
            json!({ "workspace": "default", "window": "24h" }),
        )
        .await;
    let result = &reply["result"];
    assert_eq!(result["window"], "24h", "{reply}");
    let git = &result["plugins"][0];
    assert_eq!(git["plugin"], "git");
    assert_eq!(git["network"], json!({ "count": 1, "bytes": 10 }));
    assert_eq!(git["proxy"], json!({ "count": 1, "bytes": 500 }));
    assert_eq!(git["refusals"]["count"], 1);

    let none = c
        .call(
            "activity.usage",
            json!({ "workspace": "default", "plugin": "other", "window": "all" }),
        )
        .await;
    assert_eq!(none["result"]["plugins"], json!([]));
    let bad = c
        .call(
            "activity.usage",
            json!({ "workspace": "default", "window": "1y" }),
        )
        .await;
    assert_eq!(error_code(&bad), -32602);
    let unknown = c
        .call(
            "activity.usage",
            json!({ "workspace": "nope", "window": "7d" }),
        )
        .await;
    assert_eq!(error_code(&unknown), -32001);
}
