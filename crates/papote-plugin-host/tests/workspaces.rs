//! Plugins per workspace: a plugin runs, offers tools and takes calls only in a workspace it was
//! added to; removing it stops its process there at once. With the fixture plugin `roller`, run in
//! the real runner (see `lab/mod.rs`), and Node on the PATH for the `rogue` fixture.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::lab;

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::not_found::NotFoundReason;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::view::PluginState;
use papote_core::plugin::{PluginError, PluginHost};
use papote_core::time::Timestamp;
use papote_core::view::{PatchOp, Topic};
use papote_plugin_host::{Catalog, Host, Timeouts};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn slug(s: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(s).unwrap()
}

fn host(dir: &str, timeouts: Timeouts) -> (Host, Arc<RecordingSink>) {
    let (catalog, warnings) = Catalog::load(&[PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(dir)]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sink = Arc::new(RecordingSink::default());
    let host = Host::with_timeouts(catalog, sink.clone(), "0.0.0-test", timeouts);
    (host, sink)
}

fn grants(host: &Host, ids: &[&str]) -> Vec<PluginGrant> {
    ids.iter()
        .map(|id| {
            let found = host.found();
            let m = found.valid.iter().find(|m| m.id.as_str() == *id).unwrap();
            PluginGrant::of(m, Timestamp(7))
        })
        .collect()
}

/// The values set at `["plugins", key]` on `ws`'s topic so far.
fn whole_views(sink: &RecordingSink, ws: &str, key: &str) -> Vec<Value> {
    sink.ops()
        .into_iter()
        .filter(|(topic, _)| *topic == Topic::Plugins(slug(ws)))
        .filter_map(|(_, op)| match op {
            PatchOp::Set { path, value }
                if path == papote_core::plugin::view::paths::plugin(key) =>
            {
                Some(value)
            }
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn nothing_runs_until_added_and_only_in_that_workspace() {
    let lab = lab::Lab::new();
    let (host, sink) = lab.host();
    let (a, b) = (slug("alpha"), slug("beta"));
    host.set_workspace_folder(&a, Some(lab.work()));

    // Found but not added: listed as available, drawing nothing, refusing calls.
    let snap = host.snapshot(&a);
    let roller = snap.get("roller").unwrap();
    assert_eq!(roller.added, None);
    assert_eq!(roller.state, PluginState::Idle);
    assert!(roller.tabs.is_empty() && roller.status.is_empty() && roller.cards.is_empty());
    assert_eq!(roller.name, "Roller");
    assert!(host.tools(&a).await.is_empty());
    let refused = host.call_handler(&a, "roller", "status", json!({})).await;
    assert!(
        matches!(
            refused,
            Err(PluginError::NotFound {
                reason: NotFoundReason::NotAdded,
                ..
            })
        ),
        "{refused:?}"
    );
    assert!(matches!(
        host.call_handler(&a, "nope", "status", json!({})).await,
        Err(PluginError::NotFound {
            reason: NotFoundReason::UnknownPlugin,
            ..
        })
    ));
    let id = PluginId::parse("roller").unwrap();
    assert!(matches!(
        host.call_tool(&a, &id, "roll_dice", &json!({})).await,
        Err(PluginError::NotFound { .. })
    ));
    assert!(matches!(
        host.view_source(&a, "roller", "views/tab.js").await,
        Err(PluginError::NotFound { .. })
    ));
    assert!(matches!(
        host.restart(&a, "roller").await,
        Err(PluginError::NotFound { .. })
    ));
    assert!(host.refresh_status(&a, "roller", "rolls").await.is_err());
    // The store page stays instance-wide.
    assert_eq!(host.details("roller").await.unwrap().name, "Roller");

    // Added to alpha only.
    host.set_added(&a, lab::grants(&host, &["facer", "roller"], 7));
    // (The folder set above published the view too, not added, its `noFolder` cleared.)
    let published = whole_views(&sink, "alpha", "roller");
    assert_eq!(published.len(), 2, "{published:#?}");
    assert_eq!(published[0]["added"], Value::Null);
    assert_eq!(published[1]["added"]["plugin"], "roller");
    assert_eq!(published[1]["added"]["addedAt"], 7);
    assert_eq!(published[1]["tabs"][0]["id"], "dice");
    let tools: Vec<String> = host.tools(&a).await.into_iter().map(|t| t.name).collect();
    assert_eq!(tools, ["roller__roll_dice", "roller__probe_sandbox"]);
    assert_eq!(
        host.snapshot(&a).get("roller").unwrap().state,
        PluginState::Running
    );
    assert!(host.tools(&b).await.is_empty(), "beta has nothing added");
    assert_eq!(host.snapshot(&b).get("roller").unwrap().added, None);
    assert!(whole_views(&sink, "beta", "roller").is_empty());
}

#[tokio::test]
async fn removing_stops_the_process_and_its_calls_in_flight() {
    let long = Timeouts {
        handler: Duration::from_secs(60),
        ..Timeouts::default()
    };
    let (host, sink) = host("tests/fixtures/hostile/rogue", long);
    let ws = slug("dev");
    host.set_added(&ws, grants(&host, &["rogue"]));
    let echo = host
        .call_handler(&ws, "rogue", "echo", json!({ "a": 1 }))
        .await
        .unwrap();
    assert_eq!(echo, json!({ "a": 1 }));
    assert_eq!(
        host.snapshot(&ws).get("rogue").unwrap().state,
        PluginState::Running
    );

    let pending = {
        let (host, ws) = (host.clone(), ws.clone());
        tokio::spawn(async move { host.call_handler(&ws, "rogue", "wrong_id", json!({})).await })
    };
    let start = Instant::now();
    while !sink.events().iter().any(|e| e.name == "stalled") {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "the plugin never got the call"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    host.set_added(&ws, Vec::new());
    let ended = tokio::time::timeout(Duration::from_secs(10), pending)
        .await
        .expect("the call in flight outlived the removal")
        .unwrap();
    assert!(ended.is_err(), "{ended:?}");

    let snap = host.snapshot(&ws);
    assert_eq!(snap.get("rogue").unwrap().added, None);
    assert_eq!(snap.get("rogue").unwrap().state, PluginState::Idle);
    let views = whole_views(&sink, "dev", "rogue");
    assert_eq!(views.last().unwrap()["added"], Value::Null);
    assert!(matches!(
        host.call_handler(&ws, "rogue", "echo", json!({})).await,
        Err(PluginError::NotFound { .. })
    ));
    // Nothing more is published about the stopped process.
    let before = sink.ops().len();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(sink.ops().len(), before, "{:#?}", &sink.ops()[before..]);

    // Added again: a fresh process.
    host.set_added(&ws, grants(&host, &["rogue"]));
    let echo = host
        .call_handler(&ws, "rogue", "echo", json!({ "b": 2 }))
        .await;
    assert_eq!(echo.unwrap(), json!({ "b": 2 }));
}

#[tokio::test]
async fn an_added_plugin_no_longer_found_is_listed_failed_until_removed() {
    let (host, sink) = host("tests/fixtures/hostile/rogue", Timeouts::default());
    let ws = slug("dev");
    let mut ghost = grants(&host, &["rogue"]).remove(0);
    ghost.plugin = PluginId::parse("ghost").unwrap();
    host.set_added(&ws, vec![ghost.clone()]);
    let snap = host.snapshot(&ws);
    let view = snap.get("ghost").unwrap();
    assert_eq!(view.state, PluginState::Failed);
    assert_eq!(view.added.as_ref(), Some(&ghost));
    assert!(view.error.as_deref().unwrap().contains("no longer found"));
    assert!(host.tools(&ws).await.is_empty());
    let id = PluginId::parse("ghost").unwrap();
    assert!(matches!(
        host.call_tool(&ws, &id, "x", &json!({})).await,
        Err(PluginError::NotFound { .. })
    ));

    host.set_added(&ws, Vec::new());
    assert!(!host.snapshot(&ws).plugins.contains_key("ghost"));
    assert_eq!(
        whole_views(&sink, "dev", "ghost").last(),
        Some(&Value::Null)
    );
}
