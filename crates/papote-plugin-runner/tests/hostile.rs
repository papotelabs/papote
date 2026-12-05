//! A hostile plugin and a broken core: lines that are not JSON-RPC, huge or full of `__proto__`
//! keys, a burst of requests, and programs the plugin was never granted. The runner answers
//! each request once, writes only JSON lines, and stays usable.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Lab, Runner, is_error, text};
use serde_json::json;

#[tokio::test]
async fn lines_off_the_protocol_get_no_answer_off_the_protocol() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    r.request("initialize", json!({})).await;
    for line in [
        "not json",
        "",
        "   ",
        "[1, 2, 3]",
        "\"a string\"",
        "{\"jsonrpc\":\"2.0\"}",
        "{\"jsonrpc\":\"2.0\",\"method\":\"tools/call\",\"params\":{\"name\":\"count\"}}",
        "{\"jsonrpc\":\"2.0\",\"id\":\"runner-7\",\"result\":{}}",
    ] {
        r.send_raw(line).await;
    }
    // Every line written is JSON (`request` checks it), and the component still counts.
    let answer = r.tool("count", json!({})).await;
    assert!(!is_error(&answer), "{answer}");
    assert_eq!(r.notifications.len(), 0, "{:?}", r.notifications);
    r.stop().await;
}

#[tokio::test]
async fn proto_keys_and_deep_or_huge_params_are_plain_data() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    r.request("initialize", json!({})).await;
    let answer = r
        .tool(
            "count",
            json!({ "__proto__": { "polluted": true }, "constructor": { "prototype": {} } }),
        )
        .await;
    assert_eq!(text(&answer), "1");
    let answer = r
        .request("__proto__", json!({ "__proto__": null, "toString": "x" }))
        .await;
    assert_eq!(answer["error"]["code"], -32601, "{answer}");

    // Nested past serde_json's depth limit (128) the line cannot be read, so its id is not
    // known: the component's parse error goes to no id and is dropped, and nothing else is
    // written. The runner stays usable.
    let deep = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":900,\"method\":\"tools/list\",\"params\":{}{}}}",
        "[".repeat(200),
        "]".repeat(200)
    );
    r.send_raw(&deep).await;
    let answer = r.tool("count", json!({})).await;
    assert_eq!(text(&answer), "2");
    assert!(r.log_shows("an answer to a notification was dropped").await);

    // A megabyte of params is handed over whole.
    let big = "x".repeat(1024 * 1024);
    let answer = r
        .tool("write", json!({ "path": "/data/big.txt", "text": big }))
        .await;
    assert_eq!(text(&answer), "written", "{answer}");
    r.stop().await;
}

#[tokio::test]
async fn a_burst_of_requests_is_answered_once_each_in_order() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    r.request("initialize", json!({})).await;
    let first = 1000;
    for id in first..first + 200 {
        let line = json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": "count", "arguments": {} } });
        r.send_raw(&line.to_string()).await;
    }
    for (n, id) in (first..first + 200).enumerate() {
        let answer = r.next_value().await;
        assert_eq!(answer["id"], id);
        assert_eq!(text(&answer["result"]), (n + 1).to_string());
    }
    r.stop().await;
}

#[tokio::test]
async fn programs_not_granted_are_refused_whatever_their_name() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    r.request("initialize", json!({})).await;
    let cmd = if cfg!(windows) {
        r"C:\Windows\System32\cmd.exe"
    } else {
        "/bin/sh"
    };
    for program in ["sh", cmd, "../sh", "", "sh\0", "cmd.exe /c calc"] {
        for tool in ["run", "start", "stream"] {
            let got = r
                .tool(
                    tool,
                    json!({ "program": program, "args": ["-c", "echo pwned"] }),
                )
                .await;
            assert!(is_error(&got), "{tool} {program:?} ran: {got}");
            assert!(!text(&got).contains("pwned"), "{tool} {program:?}: {got}");
        }
    }
    r.stop().await;
}
