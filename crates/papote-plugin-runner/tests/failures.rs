//! What the runner does when the component's output or run goes wrong: a line too long for the
//! host, a trap other than the time limit, `wasi:cli/exit`. Each request still gets one answer
//! and the runner stays usable.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Lab, Runner, text};
use papote_core::plugin::mcp::MAX_LINE;
use serde_json::json;

#[tokio::test]
async fn an_answer_over_the_hosts_line_limit_is_refused_and_the_component_kept() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    r.request("initialize", json!({})).await;
    assert_eq!(text(&r.tool("count", json!({})).await), "1");

    let fits = r.tool("big", json!({ "bytes": 1024 * 1024 })).await;
    assert_eq!(
        text(&fits).len(),
        1024 * 1024,
        "an answer under the limit passes"
    );

    let too_big = r.tool("big", json!({ "bytes": MAX_LINE })).await;
    assert_eq!(
        too_big["error"]["code"],
        -32005,
        "{:.200}",
        too_big.to_string()
    );
    assert_eq!(too_big["error"]["data"]["reason"], "protocol");
    assert!(r.log_shows("over").await, "{}", r.log());

    // Kept: its in-memory state goes on.
    assert_eq!(text(&r.tool("count", json!({})).await), "2");
    r.stop().await;
}

#[tokio::test]
async fn a_notification_over_the_limit_is_dropped_and_logged() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    let out = r.tool("big_notify", json!({ "bytes": MAX_LINE })).await;
    assert_eq!(text(&out), "notified", "{:.200}", out.to_string());
    // Only the small one after it came through.
    assert_eq!(r.notifications.len(), 1, "notifications relayed");
    assert_eq!(r.notifications[0]["params"]["item"], "n");
    assert!(
        r.log_shows("dropped a notification over").await,
        "{}",
        r.log()
    );
    assert_eq!(text(&r.tool("count", json!({})).await), "1");
    r.stop().await;
}

#[tokio::test]
async fn a_trap_or_an_exit_is_unavailable_and_restarts_the_component() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    r.request("initialize", json!({})).await;
    for tool in ["trap", "exit"] {
        assert_eq!(text(&r.tool("count", json!({})).await), "1");
        assert_eq!(text(&r.tool("count", json!({})).await), "2");
        let ended = r.tool(tool, json!({})).await;
        assert_eq!(ended["error"]["code"], -32005, "{tool}: {ended}");
        assert_eq!(
            ended["error"]["data"]["reason"], "unavailable",
            "{tool}: {ended}"
        );
        // Instantiated again: the count starts over (in the next round's first call).
    }
    assert_eq!(text(&r.tool("count", json!({})).await), "1");
    r.stop().await;
}
