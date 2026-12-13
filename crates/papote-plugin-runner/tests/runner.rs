//! The runner against a real component: `tests/fixtures/test-plugin.wasm`, built from
//! `test-plugin/` (see its README to rebuild it). Each test starts the runner binary through
//! `papote-process` with a start configuration computed by `papote-core` from a grant, then
//! talks JSON-RPC to it as the core would.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use std::time::{Duration, Instant};

use common::{Lab, Runner, is_error, text};
use serde_json::json;

#[tokio::test]
async fn initialize_list_and_call_tools() {
    let lab = Lab::new();
    let config = lab.config();
    let mut r = Runner::start(&config).await;

    let init = r.request("initialize", json!({})).await;
    assert_eq!(
        init["result"]["serverInfo"]["name"], "test-plugin",
        "{init}"
    );
    let list = r.request("tools/list", json!({})).await;
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(
        names.contains(&"count") && names.contains(&"spin"),
        "{list}"
    );

    assert_eq!(text(&r.tool("count", json!({})).await), "1");
    assert_eq!(text(&r.tool("count", json!({})).await), "2");
    // Only PAPOTE_PLUGIN and PAPOTE_WORKSPACE (the slug, not the folder) are in its environment.
    assert_eq!(text(&r.tool("env", json!({})).await), "demo|acme|2");

    let notified = r.tool("notify", json!({})).await;
    assert_eq!(text(&notified), "notified");
    // The push is relayed; the line with an `id` it tried to slip in is not.
    assert_eq!(r.notifications.len(), 1, "{:?}", r.notifications);
    assert_eq!(r.notifications[0]["method"], "status.changed");
    let unknown = r.request("nope", json!({})).await;
    assert_eq!(unknown["error"]["code"], -32601);
    assert!(
        r.log_shows("a stray print").await,
        "the component's stdout goes to stderr: {}",
        r.log()
    );

    // The compiled code was kept, under the configured cache folder.
    let cached: Vec<_> = std::fs::read_dir(lab.path("compiled/demo"))
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "cwasm"))
        .collect();
    assert_eq!(cached.len(), 1);
    r.stop().await;

    // A second start loads it, and works the same.
    let mut again = Runner::start(&config).await;
    assert_eq!(text(&again.tool("count", json!({})).await), "1");
    again.stop().await;
}

#[tokio::test]
async fn a_timeout_restarts_the_component_and_the_runner_stays_usable() {
    let lab = Lab::new();
    let mut config = lab.config();
    config.limits.tool_call_ms = 500;
    let mut r = Runner::start(&config).await;
    r.request("initialize", json!({})).await;
    assert_eq!(text(&r.tool("count", json!({})).await), "1");

    let started = Instant::now();
    let spun = r.tool("spin", json!({})).await;
    let took = started.elapsed();
    assert_eq!(spun["error"]["code"], -32005, "{spun}");
    assert_eq!(spun["error"]["data"]["reason"], "timeout", "{spun}");
    assert!(
        took >= Duration::from_millis(450) && took < Duration::from_secs(10),
        "ended after {took:?}"
    );

    // Usable again, with its in-memory state gone (accepted: row 130 D3).
    assert_eq!(text(&r.tool("count", json!({})).await), "1");
    r.stop().await;
}

#[tokio::test]
async fn preopens_give_exactly_the_granted_folders() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;

    let read = r.tool("read", json!({ "path": "/workspace/a.txt" })).await;
    assert_eq!(text(&read), "inside", "{read}");

    // Read-only root: no write.
    let write = r
        .tool(
            "write",
            json!({ "path": "/workspace/new.txt", "text": "x" }),
        )
        .await;
    assert!(text(&write).starts_with("PermissionDenied"), "{write}");
    assert!(!lab.path("ws/new.txt").exists());

    // The read-write root below it, by its fixed name.
    let out = r
        .tool(
            "write",
            json!({ "path": "/workspace/out/b.txt", "text": "made" }),
        )
        .await;
    assert_eq!(text(&out), "written", "{out}");
    assert_eq!(
        std::fs::read_to_string(lab.path("ws/out/b.txt")).unwrap(),
        "made"
    );

    // `${data}` is always there, read-write.
    let data = r
        .tool("write", json!({ "path": "/data/state.json", "text": "{}" }))
        .await;
    assert_eq!(text(&data), "written", "{data}");

    // `..` out of a root: refused by the pre-open (cap-std), not-permitted.
    for escape in [
        "/workspace/../outside.txt",
        "/workspace/out/../../outside.txt",
    ] {
        let got = r.tool("read", json!({ "path": escape })).await;
        assert!(
            text(&got).starts_with("PermissionDenied"),
            "{escape}: {got}"
        );
    }
    // The host path itself, and roots not granted: no pre-open has that name.
    let host_path = lab.path("outside.txt").display().to_string();
    for escape in [host_path.as_str(), "/home/x", "/compiled"] {
        let got = r.tool("read", json!({ "path": escape })).await;
        assert!(is_error(&got), "{escape} was reached: {got}");
        assert!(text(&got).contains("pre-opened"), "{escape}: {got}");
    }
    r.stop().await;
}

/// A call waiting on the host (here a `settings.get` the core never answers) is not stopped by
/// the epoch deadline, which counts guest time only: the whole call's bound, its limit plus a
/// little slack, ends it, and the component is instantiated again.
#[tokio::test]
async fn a_host_wait_past_the_limit_ends_the_call_and_the_runner_stays_usable() {
    let lab = Lab::new();
    let mut config = lab.config();
    config.limits.tool_call_ms = 300;
    let mut r = Runner::start(&config).await;
    r.request("initialize", json!({})).await;
    assert_eq!(text(&r.tool("count", json!({})).await), "1");

    let started = Instant::now();
    let waited = r.tool("settings", json!({})).await;
    let took = started.elapsed();
    assert_eq!(waited["error"]["code"], -32005, "{waited}");
    assert_eq!(waited["error"]["data"]["reason"], "timeout", "{waited}");
    assert_eq!(r.unanswered.len(), 1, "{:?}", r.unanswered);
    assert_eq!(r.unanswered[0]["method"], "settings.get");
    assert!(
        took >= Duration::from_millis(1200) && took < Duration::from_secs(10),
        "ended after {took:?}: the limit and the slack"
    );

    assert_eq!(text(&r.tool("count", json!({})).await), "1");
    r.stop().await;
}
