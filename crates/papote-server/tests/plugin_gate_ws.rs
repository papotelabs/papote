//! The confirmation gate on a plugin's tool over the socket (Node on the PATH), with the real
//! plugin host reading the manifest's `confirm`: the host crate's `teller` fixture, copied with
//! its `wait` tool marked `hard-to-undo`. `wait` never answers, so a turn that ends after the
//! decline proves the tool was never called.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// `teller`, its `wait` behind the gate, in a folder of `root`.
fn gated_teller(root: &Path) -> Catalog {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../papote-plugin-host/tests/fixtures/events/teller");
    let dir = root.join("teller");
    copy_dir(&fixture, &dir);
    let path = dir.join("plugin.json");
    let mut manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    manifest["confirm"] = json!({ "wait": "hard-to-undo" });
    std::fs::write(&path, manifest.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[root.to_path_buf()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

#[tokio::test]
async fn a_marked_plugin_tool_waits_on_the_gate_and_a_decline_never_calls_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (port, provider) = start_with(gated_teller(tmp.path())).await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let conv = c.create().await;
    // Only most important, the default, lets a marked tool through: a level that asks before it.
    let choice = json!({ "conversation": conv, "choice": { "approvalMode": "ask-large" } });
    c.call("conversation.choose", choice).await;
    let topic = format!("conversation/{conv}");
    c.call("sub", json!({ "topic": topic })).await;
    provider.push_tool_call("toolu_w", "teller__wait", json!({ "for": "ever" }));
    provider.push_text("Not waiting.");
    c.call(
        "conversation.send",
        json!({ "conversation": conv, "text": "Wait." }),
    )
    .await;

    let mut seq = 0;
    let waiting = c
        .patches_until(&topic, &mut seq, |op| sets_state(op, "needs-you"))
        .await;
    let card = waiting
        .iter()
        .flat_map(|p| p["ops"].as_array().cloned().unwrap_or_default())
        .rfind(|op| op["path"][0] == "cards")
        .unwrap()["value"]
        .clone();
    assert_eq!(card["kind"], "confirmation");
    assert_eq!(card["status"], "pending");
    assert_eq!(card["toolCallId"], "toolu_w");
    assert_eq!(card["data"]["source"], "gate");
    assert_eq!(card["data"]["tool"], "teller.wait");
    assert_eq!(card["data"]["why"], "hard-to-undo");
    assert_eq!(card["data"]["action"], "Teller: wait");

    let answer = json!({ "card": card["id"], "answer": { "kind": "confirmation",
        "choice": "decline", "reason": "Not now" } });
    let answered = c.call("card.answer", answer).await;
    assert!(answered["result"]["resumed"].is_string(), "{answered}");
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;

    let request = provider.requests().pop().unwrap();
    let result = serde_json::to_value(&request.messages.last().unwrap().blocks[0]).unwrap();
    // A plugin tool's result reaches the model marked as the plugin's channel, the gate's
    // decline included.
    assert_eq!(
        result["content"],
        papote_core::plugin::plugin_text::mark_output(
            "teller",
            "The person declined to run teller.wait. Reason: Not now."
        )
    );
    assert_eq!(result["isError"], true, "{result}");
}
