//! `slot.list`, `slot.changed` and the lent views of a plugin's view, against real plugin
//! processes (Node on the PATH): `board` offers the view slot `board.panel`, as the Dashboard
//! does; `runs` lends two panels (one only in a workspace with a `.git` folder) and one entry
//! the core cannot use; `flaky` lends one, but its backend fails at once; `quiet` lends nothing.

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

/// The fixtures, with `ids` added to `dev` in that order.
fn host(ids: &[&str]) -> Host {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/panels");
    let (catalog, warnings) = Catalog::load(&[dir]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
    added(&host, ids);
    host
}

fn added(host: &Host, ids: &[&str]) {
    let found = host.found();
    let grants = ids
        .iter()
        .map(|id| PluginGrant::of(found.get(id).unwrap(), Timestamp(0)))
        .collect();
    host.set_added(&ws(), grants);
}

/// Has the board's backend send `slot.list` with `params`; the core's answer, or its error.
async fn ask(host: &Host, params: Value) -> Value {
    host.call_handler(&ws(), "board", "list", params)
        .await
        .unwrap()
}

async fn list(host: &Host) -> Value {
    let got = ask(host, json!({ "slot": "board.panel" })).await;
    assert!(got["error"].is_null(), "{got}");
    got["result"].clone()
}

fn names(answer: &Value) -> Vec<String> {
    answer["contributions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            format!(
                "{}.{}",
                c["plugin"].as_str().unwrap(),
                c["id"].as_str().unwrap()
            )
        })
        .collect()
}

/// The `slot.changed` notifications the board heard, once it has heard `count` (5 s at most).
async fn heard(host: &Host, count: usize) -> Vec<Value> {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let all = host
            .call_handler(&ws(), "board", "heard", json!({}))
            .await
            .unwrap();
        let changed: Vec<Value> = all
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["method"] == "slot.changed")
            .cloned()
            .collect();
        if changed.len() >= count || Instant::now() > until {
            return changed;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn the_owner_lists_the_panels_lent_with_their_fields() {
    let host = host(&["board", "runs", "flaky"]);
    let answer = list(&host).await;
    // No folder: the `.git` panel is not offered. `flaky` has not failed yet: it never started.
    assert_eq!(names(&answer), ["runs.latest", "flaky.status"]);
    assert_eq!(
        answer["contributions"][0],
        json!({ "plugin": "runs", "id": "latest", "title": "Runs", "icon": "play",
            "view": "panels/latest.js", "priority": 0,
            "entry": { "description": "The latest runs and their state.", "width": 2,
                "height": 3 } })
    );
    assert_eq!(answer["unavailable"], json!([]));
    assert_eq!(
        answer["plugins"],
        json!([{ "id": "board", "name": "Board" }, { "id": "runs", "name": "Runs" },
            { "id": "flaky", "name": "Flaky" }])
    );
    assert_eq!(
        answer["withheld"],
        json!([{ "plugin": "runs", "id": "branch", "reason": "when" }])
    );
    assert_eq!(
        answer["errors"],
        json!([{ "plugin": "runs", "contribution": "broken",
            "message": "\"width\" must be integer" }])
    );
}

#[tokio::test]
async fn only_the_owner_lists_and_only_a_view_slot() {
    let host = host(&["board", "runs"]);
    for (params, code) in [
        (json!({ "slot": "runs.panel" }), -32001),
        (json!({ "slot": "board.tiles" }), -32001),
        (json!({ "slot": "board.sources" }), -32602),
        (json!({ "slot": "board.panel", "args": {} }), -32602),
    ] {
        let got = ask(&host, params.clone()).await;
        assert_eq!(got["error"]["code"], code, "{params}: {got}");
        assert!(got["result"].is_null(), "{got}");
    }
}

#[tokio::test]
async fn a_lent_view_is_served_in_its_plugin_view_and_its_source_loads() {
    let host = host(&["board", "runs"]);
    let snapshot = host.snapshot(&ws());
    let served = serde_json::to_value(&snapshot.plugins["runs"]).unwrap();
    // Every entry with a readable `id` and `view`; whether it is offered now is slot.list's.
    assert_eq!(
        served["slotViews"],
        json!([
            { "slot": "board.panel", "id": "latest", "title": "Runs", "icon": "play",
              "view": "panels/latest.js" },
            { "slot": "board.panel", "id": "branch", "title": "Branch",
              "view": "panels/branch.js" }
        ])
    );
    let owner = serde_json::to_value(&snapshot.plugins["board"]).unwrap();
    assert_eq!(owner["slotViews"], json!([]));
    // Not added: nothing is served, as for every contribution.
    let flaky = serde_json::to_value(&snapshot.plugins["flaky"]).unwrap();
    assert_eq!(flaky["slotViews"], json!([]));
    let source = host
        .view_source(&ws(), "runs", "panels/latest.js")
        .await
        .unwrap();
    assert!(source.contains("lent to board.panel"), "{source}");
}

#[tokio::test]
async fn a_failed_contributor_is_unavailable_and_the_owner_is_told() {
    let host = host(&["board", "runs", "flaky"]);
    // The board runs and has heard nothing yet.
    assert!(heard(&host, 0).await.is_empty());
    let failed = host
        .call_handler(&ws(), "flaky", "anything", json!({}))
        .await;
    assert!(failed.is_err(), "{failed:?}");
    let told = heard(&host, 1).await;
    assert_eq!(
        told,
        [json!({ "method": "slot.changed", "params": { "slot": "board.panel" } })]
    );
    let answer = list(&host).await;
    assert_eq!(names(&answer), ["runs.latest"]);
    let unavailable = answer["unavailable"].as_array().unwrap();
    assert_eq!(unavailable.len(), 1, "{answer}");
    assert_eq!(unavailable[0]["plugin"], "flaky");
    assert_eq!(unavailable[0]["reason"], "failed");
    assert!(
        unavailable[0]["message"]
            .as_str()
            .unwrap()
            .contains("no luck today"),
        "{answer}"
    );
    // A restart leaves the failed state (told), starts it again and it fails again (told).
    assert!(host.restart(&ws(), "flaky").await.is_err());
    assert_eq!(heard(&host, 3).await.len(), 3);
    assert_eq!(names(&list(&host).await), ["runs.latest"]);
}

#[tokio::test]
async fn adding_removing_and_the_folder_tell_the_owner() {
    let host = host(&["board", "runs"]);
    assert_eq!(names(&list(&host).await), ["runs.latest"]);
    // A plugin that lends nothing to the board changes nothing it is told.
    added(&host, &["board", "runs"]);
    added(&host, &["board"]);
    assert_eq!(heard(&host, 1).await.len(), 1);
    assert!(names(&list(&host).await).is_empty());
    added(&host, &["board", "runs"]);
    assert_eq!(heard(&host, 2).await.len(), 2);
    // A folder with `.git`: the branch panel is offered, first by its priority.
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir(folder.path().join(".git")).unwrap();
    host.set_workspace_folder(&ws(), Some(folder.path().to_owned()));
    assert_eq!(heard(&host, 3).await.len(), 3);
    let answer = list(&host).await;
    assert_eq!(names(&answer), ["runs.branch", "runs.latest"]);
    assert_eq!(
        answer["contributions"][0]["entry"],
        json!({ "height": "fit" })
    );
    assert_eq!(answer["contributions"][0]["priority"], 5);
}

#[tokio::test]
async fn a_plugin_removed_while_its_panel_is_saved_reads_as_not_added() {
    let host = host(&["board", "runs"]);
    assert_eq!(names(&list(&host).await), ["runs.latest"]);
    added(&host, &["board"]);
    assert_eq!(heard(&host, 1).await.len(), 1);
    let answer = list(&host).await;
    // The saved `runs.latest` is in no list and `runs` is not among the plugins: not added.
    assert_eq!(
        answer["plugins"],
        json!([{ "id": "board", "name": "Board" }])
    );
    assert_eq!(answer["contributions"], json!([]));
    assert_eq!(answer["withheld"], json!([]));
    assert_eq!(answer["errors"], json!([]));
    // The plugins the core knows but are not added are named apart, in the order found, so
    // the saved panel says "Runs" rather than `runs`.
    assert_eq!(
        answer["notAdded"],
        json!([{ "id": "flaky", "name": "Flaky" }, { "id": "quiet", "name": "Quiet one" },
            { "id": "runs", "name": "Runs" }])
    );
    // A plugin that lends nothing changes `plugins`, so adding it tells the owner too.
    added(&host, &["board", "quiet"]);
    assert_eq!(heard(&host, 2).await.len(), 2);
    assert_eq!(
        list(&host).await["plugins"],
        json!([{ "id": "board", "name": "Board" }, { "id": "quiet", "name": "Quiet one" }])
    );
}
