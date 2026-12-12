//! `windowConsole.report` and `papote.window_console` end to end: the shell reports its console
//! over the socket, a scripted model reads it back through the tool.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::{Value, json};

const XTERM: &str =
    "terminal: xterm could not be loaded TypeError: Cannot assign to read only property 'toString'";

fn entry(level: &str, text: &str) -> Value {
    json!({ "time": 1_800_000_000_000_i64, "level": level, "source": "console", "text": text })
}

/// The text of the tool result that answered the model call `request`.
fn result_text(provider: &papote_core::fakes::ScriptedProvider, request: usize) -> String {
    let requests = provider.requests();
    let block =
        serde_json::to_value(&requests[request].messages.last().unwrap().blocks[0]).unwrap();
    assert_eq!(block["isError"], false, "{block}");
    block["content"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn the_model_reads_what_the_window_reported() {
    let (port, provider) = start().await;
    let mut shell = Client::connect(port).await;
    shell.call("hello", json!({ "api": 1 })).await;
    let token = "ab12".repeat(16);
    assert_eq!(token.len(), 64);
    let reported = shell
        .call(
            "windowConsole.report",
            json!({ "window": "page-1", "entries": [
                entry("error", XTERM),
                entry("warn", &format!("deprecated call with key {token}")),
            ] }),
        )
        .await;
    assert_eq!(reported["result"], json!({}), "{reported}");

    let id = shell.create().await;
    let topic = format!("conversation/{id}");
    shell.call("sub", json!({ "topic": topic })).await;
    provider.push_tool_call("toolu_1", "papote__window_console", json!({}));
    provider.push_tool_call(
        "toolu_2",
        "papote__window_console",
        json!({ "level": "warn" }),
    );
    provider.push_tool_call(
        "toolu_3",
        "papote__window_console",
        json!({ "grep": "xterm" }),
    );
    provider.push_text("Read.");
    shell
        .call(
            "conversation.send",
            json!({ "conversation": id, "text": "What does my window say?" }),
        )
        .await;
    let mut seq = 0;
    shell
        .patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;

    let requests = provider.requests();
    assert_eq!(requests.len(), 4);
    assert!(
        requests[0]
            .tools
            .iter()
            .any(|t| t.name == "papote__window_console"),
        "the tool is not offered"
    );

    let all = result_text(&provider, 1);
    assert!(all.contains(XTERM), "{all}");
    assert!(all.contains("error console"), "{all}");
    assert!(all.contains("window page-1"), "{all}");
    assert!(
        all.contains(papote_core::plugin::browser::UNTRUSTED_OPEN)
            && all
                .trim_end()
                .ends_with(papote_core::plugin::browser::UNTRUSTED_CLOSE),
        "{all}"
    );
    assert!(all.contains("[redacted]"), "{all}");
    assert!(!all.contains(&token), "{all}");

    let warns = result_text(&provider, 2);
    assert!(warns.contains("deprecated call"), "{warns}");
    assert!(
        warns.contains("[redacted]") && !warns.contains(&token),
        "{warns}"
    );
    assert!(!warns.contains("xterm"), "{warns}");

    let grep = result_text(&provider, 3);
    assert!(grep.contains(XTERM), "{grep}");
    assert!(!grep.contains("deprecated call"), "{grep}");
}

#[tokio::test]
async fn a_malformed_report_is_invalid_params() {
    let (port, _provider) = start().await;
    let mut shell = Client::connect(port).await;
    shell.call("hello", json!({ "api": 1 })).await;
    for params in [
        json!({}),
        json!({ "window": "page-1", "entries": [] }),
        json!({ "window": "a b", "entries": [entry("error", "x")] }),
        json!({ "window": "w", "entries": [entry("info", "x")] }),
        json!({ "window": "w", "entries": [entry("error", "x")], "extra": 1 }),
    ] {
        let answer = shell.call("windowConsole.report", params.clone()).await;
        assert_eq!(answer["error"]["code"], -32602, "{params}: {answer}");
    }
}
