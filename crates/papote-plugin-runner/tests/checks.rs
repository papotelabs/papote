//! The runner's checks against a real component: answers off the protocol never reach the core
//! as they are, the memory cap is an error the plugin can catch, and a granted folder that is
//! missing fails the start.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Lab, Runner, is_error, text};
use serde_json::{Value, json};

#[tokio::test]
async fn an_answer_off_the_protocol_becomes_a_protocol_error_for_that_request() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    r.request("initialize", json!({})).await;

    for method in [
        "bad/other-id",
        "bad/not-json",
        "bad/request",
        "bad/notification",
        "bad/neither",
        "bad/array",
        "bad/silent",
    ] {
        let id = r.next_id();
        let line = r.request_raw(method).await;
        let answer: Value = serde_json::from_str(&line)
            .unwrap_or_else(|e| panic!("{method}: not JSON ({e}): {line}"));
        assert_eq!(answer["id"], id, "{method}: {line}");
        assert_eq!(answer["error"]["code"], -32005, "{method}: {line}");
        assert_eq!(
            answer["error"]["data"]["reason"], "protocol",
            "{method}: {line}"
        );
        assert!(answer.get("result").is_none(), "{method}: {line}");
    }
    assert!(r.log_shows("bad/other-id").await, "logged: {}", r.log());

    // A well-formed answer on two lines is kept, on one line.
    let id = r.next_id();
    let line = r.request_raw("good/multiline").await;
    let answer: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(answer, json!({ "jsonrpc": "2.0", "id": id, "result": {} }));

    // The component was not restarted: its state is intact.
    assert_eq!(text(&r.tool("count", json!({})).await), "1");
    assert_eq!(text(&r.tool("count", json!({})).await), "2");
    r.stop().await;
}

#[tokio::test]
async fn going_past_the_memory_cap_is_an_error_the_plugin_catches() {
    let lab = Lab::new();
    // The default cap, 256 MiB: a refused growth commits nothing, so this is cheap.
    let config = lab.config();
    assert_eq!(config.limits.memory_bytes, 256 * 1024 * 1024);
    let mut r = Runner::start(&config).await;
    r.request("initialize", json!({})).await;
    assert_eq!(text(&r.tool("count", json!({})).await), "1");

    let refused = r.tool("alloc", json!({ "mib": 300 })).await;
    assert!(is_error(&refused), "{refused}");
    assert!(text(&refused).starts_with("refused"), "{refused}");
    assert!(r.log_shows("refused a memory growth").await, "{}", r.log());

    // No trap: the next calls work and the in-memory state survived.
    let small = r.tool("alloc", json!({ "mib": 8 })).await;
    assert_eq!(text(&small), "allocated 8", "{small}");
    assert_eq!(text(&r.tool("count", json!({})).await), "2");
    r.stop().await;
}

#[tokio::test]
async fn a_smaller_cap_refuses_sooner() {
    let lab = Lab::new();
    let mut config = lab.config();
    config.limits.memory_bytes = 32 * 1024 * 1024;
    let mut r = Runner::start(&config).await;
    r.request("initialize", json!({})).await;

    let refused = r.tool("alloc", json!({ "mib": 64 })).await;
    assert!(text(&refused).starts_with("refused"), "{refused}");
    let small = r.tool("alloc", json!({ "mib": 4 })).await;
    assert_eq!(text(&small), "allocated 4", "{small}");
    r.stop().await;
}

#[tokio::test]
async fn a_missing_granted_folder_fails_the_start_with_a_clear_message() {
    let lab = Lab::new();
    let config = lab.config();
    std::fs::remove_dir_all(lab.path("ws")).unwrap();
    let r = Runner::start(&config).await;
    let (success, log) = r.ended().await;
    assert!(!success, "the runner started without its workspace: {log}");
    assert!(
        log.contains("/workspace") && log.contains("does not exist"),
        "{log}"
    );
    // Its own folders are still made when they are missing.
    std::fs::create_dir_all(lab.path("ws/out")).unwrap();
    std::fs::remove_dir_all(lab.path("data")).unwrap();
    let mut again = Runner::start(&config).await;
    assert_eq!(text(&again.tool("count", json!({})).await), "1");
    assert!(lab.path("data").is_dir());
    again.stop().await;
}
