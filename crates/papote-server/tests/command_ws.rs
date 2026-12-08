//! `papote.run_trimmed` end to end over the socket, with a real program: the core's grant
//! changed on Settings (`settings.changeCoreGrant`), the approval mode set with
//! `conversation.choose`, a turn running a granted shell, and the saved output read back with
//! `conversation.output`. No `rtk` is beside the test executable, so the result says it is not
//! compacted.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::json;

/// A shell on every OS, and the arguments that make it print `hello`.
fn shell() -> (&'static str, Vec<&'static str>) {
    if cfg!(windows) {
        ("cmd", vec!["/c", "echo hello"])
    } else {
        ("sh", vec!["-c", "echo hello"])
    }
}

#[tokio::test]
async fn a_granted_shell_runs_in_a_turn_and_its_output_is_kept() {
    let app_data = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let (port, provider) = start_sandboxed(
        papote_plugin_host::Catalog::default(),
        sandbox(app_data.path()),
    )
    .await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    let empty = c
        .call("settings.coreGrant", json!({ "workspace": "default" }))
        .await;
    assert_eq!(
        empty["result"],
        json!({ "programs": [], "network": [], "blocked": [] }),
        "{empty}"
    );
    let (program, args) = shell();
    let changed = c
        .call(
            "settings.changeCoreGrant",
            json!({ "workspace": "default", "change": {
                "addPrograms": [program], "addNetwork": ["https://crates.io"] } }),
        )
        .await;
    let granted = &changed["result"]["programs"][0];
    assert_eq!(granted["name"], program, "{changed}");
    assert!(granted["path"].is_string(), "found on PATH: {changed}");
    assert_eq!(granted["large"], "any-code");
    assert_eq!(changed["result"]["network"], json!(["https://crates.io"]));
    let bad = c
        .call(
            "settings.changeCoreGrant",
            json!({ "workspace": "default", "change": { "addPrograms": ["/bin/sh"] } }),
        )
        .await;
    assert_eq!(bad["error"]["code"], -32602, "{bad}");

    let set = c
        .call(
            "settings.set",
            json!({ "workspace": "default",
                "settings": { "folder": folder.path().to_string_lossy() } }),
        )
        .await;
    assert!(set["result"].is_object(), "{set}");
    let id = c.create().await;
    let chosen = c
        .call(
            "conversation.choose",
            json!({ "conversation": id, "choice": { "approvalMode": "never" } }),
        )
        .await;
    assert_eq!(
        chosen["result"]["conversation"]["approvalMode"], "never",
        "{chosen}"
    );

    let mut argv = vec![program];
    argv.extend(args);
    provider.push_tool_call("toolu_1", "papote__run_trimmed", json!({ "argv": argv }));
    provider.push_text("It said hello.");
    let topic = format!("conversation/{id}");
    c.call("sub", json!({ "topic": topic })).await;
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Say hello." }),
    )
    .await;
    let mut seq = 0;
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;

    let request = provider.requests().pop().unwrap();
    let result = serde_json::to_value(&request.messages.last().unwrap().blocks[0]).unwrap();
    let content = result["content"].as_str().unwrap();
    assert!(
        content.starts_with("[not compacted: no rtk filter for \"")
            && content.contains("exit code 0 · 1 lines · output out_1]")
            && content.contains("hello"),
        "{result}"
    );
    assert_eq!(result["isError"], false);
    assert_eq!(result["command"]["exitCode"], 0, "{result}");
    assert_eq!(result["command"]["output"], "out_1");

    let page = c
        .call(
            "conversation.output",
            json!({ "conversation": id, "output": "out_1" }),
        )
        .await;
    assert_eq!(page["result"]["exitCode"], 0, "{page}");
    assert!(page["result"]["text"].as_str().unwrap().contains("hello"));
    assert_eq!(page["result"]["argv"], json!(argv));
    let missing = c
        .call(
            "conversation.output",
            json!({ "conversation": id, "output": "out_7" }),
        )
        .await;
    assert_eq!(missing["error"]["code"], -32001, "{missing}");
    assert_eq!(missing["error"]["data"]["reason"], "unknown-output");
}

#[tokio::test]
async fn without_a_sandbox_the_command_methods_say_so() {
    let (port, _provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let reply = c
        .call("settings.coreGrant", json!({ "workspace": "default" }))
        .await;
    assert_eq!(
        reply["error"]["message"], "conflict: commands are not available here",
        "{reply}"
    );
}
