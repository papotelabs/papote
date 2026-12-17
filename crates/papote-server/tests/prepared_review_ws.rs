//! The review of a conversation an agent prepared, over the socket: `conversation.setTags`,
//! `conversation.setWorkPlace`, `conversation.rename` and `conversation.choose` on the unsent
//! task; `conversation.reject`, which deletes it restorably and tells the preparer at its next
//! step; and the refusals once the task was sent.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_core::fakes::ScriptedProvider;
use serde_json::{Value, json};

const HELPER: &str = "---\nname: helper\ndescription: Helps.\n---\nHelp the agent that calls you.";

/// Sends `text` in `conv` and waits for its turn to end.
async fn run_turn(c: &mut Client, conv: &str, text: &str) {
    let topic = format!("conversation/{conv}");
    let mut seq = c.resub(&topic).await["seq"].as_u64().unwrap();
    let sent = c
        .call(
            "conversation.send",
            json!({ "conversation": conv, "text": text }),
        )
        .await;
    assert!(sent["result"]["turn"].is_string(), "{sent}");
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;
    // `your-turn` is published before the turn's loop lets go of the conversation.
    c.wait_until_let_go(conv).await;
}

/// The conversations of `default` an agent prepared, by id.
async fn prepared(c: &mut Client) -> Vec<Value> {
    let snap = c.resub("workspace/default").await;
    let mut found: Vec<Value> = snap["snapshot"]["conversations"]
        .as_object()
        .unwrap()
        .values()
        .filter(|v| v.get("preparedBy").is_some())
        .cloned()
        .collect();
    found.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    found
}

/// The caller's turn prepares a conversation for `helper` with `task`: its header.
async fn prepare(c: &mut Client, provider: &ScriptedProvider, caller: &str, task: &str) -> Value {
    let before = prepared(c).await;
    provider.push_tool_call(
        "toolu_1",
        "papote__call_agent",
        json!({ "agent": "helper", "task": task, "mode": "new" }),
    );
    provider.push_text("Prepared.");
    run_turn(c, caller, "Get the change reviewed.").await;
    prepared(c)
        .await
        .into_iter()
        .find(|p| !before.contains(p))
        .expect("a prepared conversation")
}

/// A server whose workspace has the agent `helper`, and a caller that never asks.
async fn setup() -> (
    Client,
    std::sync::Arc<ScriptedProvider>,
    String,
    tempfile::TempDir,
) {
    let work = tempfile::tempdir().unwrap();
    let agents = work.path().join(".papote").join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(agents.join("helper.md"), HELPER).unwrap();
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let folder = work.path().to_string_lossy().into_owned();
    let set = json!({ "workspace": "default", "settings": { "folder": folder } });
    assert!(c.call("settings.set", set).await.get("error").is_none());
    let caller = c.create().await;
    let never = json!({ "conversation": caller, "choice": { "approvalMode": "never" } });
    let chose = c.call("conversation.choose", never).await;
    assert!(chose.get("error").is_none(), "{chose}");
    (c, provider, caller, work)
}

/// The `status` of the caller's card for the call that prepared `id`: the `notification` whose
/// button opens it.
async fn card_status(c: &mut Client, caller: &str, id: &str) -> Value {
    let snap = c.resub(&format!("conversation/{caller}")).await;
    let opens = format!("?c={id}");
    snap["snapshot"]["cards"]
        .as_object()
        .unwrap()
        .values()
        .find(|card| {
            card["kind"] == "notification"
                && card["data"]["action"]["link"]
                    .as_str()
                    .is_some_and(|l| l.ends_with(&opens))
        })
        .unwrap_or_else(|| panic!("no card opens {id}: {snap}"))["status"]
        .clone()
}

/// The text the caller's next step was sent last: where the notes go.
async fn callers_next_step(c: &mut Client, provider: &ScriptedProvider, caller: &str) -> String {
    provider.push_text("Noted.");
    run_turn(c, caller, "What now?").await;
    let request = provider.requests().pop().unwrap();
    serde_json::to_string(&request.messages.last().unwrap().blocks).unwrap()
}

fn code(reply: &Value) -> i64 {
    reply["error"]["code"]
        .as_i64()
        .unwrap_or_else(|| panic!("{reply}"))
}

#[tokio::test]
async fn the_unsent_task_is_edited_then_rejected_and_the_preparer_told() {
    let (mut c, provider, caller, _work) = setup().await;
    let conv = prepare(&mut c, &provider, &caller, "Review the change.").await;
    let id = conv["id"].as_str().unwrap().to_owned();
    assert_eq!(conv["nextMessage"], "Review the change.", "{conv}");

    let tagged = c
        .call(
            "conversation.setTags",
            json!({ "conversation": id, "tags": ["Needs  Review", "BUG", "bug"] }),
        )
        .await;
    assert_eq!(
        tagged["result"]["conversation"]["tags"],
        json!(["needs-review", "bug"]),
        "{tagged}"
    );
    let too_many: Vec<String> = (0..13).map(|i| format!("t{i}")).collect();
    let refused = c
        .call(
            "conversation.setTags",
            json!({ "conversation": id, "tags": too_many }),
        )
        .await;
    assert_eq!(code(&refused), -32602);

    // No plugin makes folders here, and the caller has none to share.
    for place in ["own", "shared"] {
        let refused = c
            .call(
                "conversation.setWorkPlace",
                json!({ "conversation": id, "place": place }),
            )
            .await;
        assert_eq!(code(&refused), -32602, "{place}");
    }
    let placed = c
        .call(
            "conversation.setWorkPlace",
            json!({ "conversation": id, "place": "workspace" }),
        )
        .await;
    assert!(placed["result"]["conversation"].is_object(), "{placed}");

    let renamed = c
        .call(
            "conversation.rename",
            json!({ "conversation": id, "title": "Review it" }),
        )
        .await;
    assert_eq!(renamed["result"]["conversation"]["title"], "Review it");
    let chosen = c
        .call(
            "conversation.choose",
            json!({ "conversation": id, "choice": { "agent": "assistant" } }),
        )
        .await;
    let header = &chosen["result"]["conversation"];
    assert_eq!(header["agent"], "assistant", "{chosen}");
    assert_eq!(header["nextMessage"], "Review the change.", "still unsent");

    let rejected = c
        .call(
            "conversation.reject",
            json!({ "conversation": id, "reason": "Not now." }),
        )
        .await;
    assert!(rejected["result"]["undoMs"].is_number(), "{rejected}");
    assert!(prepared(&mut c).await.is_empty(), "it left the lists");
    // The caller's card for the call says so.
    assert_eq!(card_status(&mut c, &caller, &id).await, "declined");

    // The preparer's next step is told.
    let said = callers_next_step(&mut c, &provider, &caller).await;
    assert!(
        said.contains("the person rejected the conversation"),
        "{said}"
    );
    assert!(said.contains("Their reason: Not now."), "{said}");

    // Restorable as a deletion; the card is no longer rejected, and the preparer is told.
    let restored = c
        .call("conversation.restore", json!({ "conversation": id }))
        .await;
    assert_eq!(restored["result"]["conversation"]["id"], id, "{restored}");
    assert_eq!(card_status(&mut c, &caller, &id).await, Value::Null);
    let said = callers_next_step(&mut c, &provider, &caller).await;
    assert!(said.contains("undid their rejection"), "{said}");
}

#[tokio::test]
async fn reject_and_work_place_are_refused_once_the_task_was_sent() {
    let (mut c, provider, caller, _work) = setup().await;
    let conv = prepare(&mut c, &provider, &caller, "Review the change.").await;
    let id = conv["id"].as_str().unwrap().to_owned();
    provider.push_text("Reviewed.");
    run_turn(&mut c, &id, "Review the change.").await;

    let rejected = c
        .call("conversation.reject", json!({ "conversation": id }))
        .await;
    assert_eq!(code(&rejected), -32002);
    let placed = c
        .call(
            "conversation.setWorkPlace",
            json!({ "conversation": id, "place": "workspace" }),
        )
        .await;
    assert_eq!(code(&placed), -32002);
    // A conversation no agent prepared has no review.
    let plain = c
        .call("conversation.reject", json!({ "conversation": caller }))
        .await;
    assert_eq!(code(&plain), -32602);
    // Tags are any conversation's, sent or not.
    let tagged = c
        .call(
            "conversation.setTags",
            json!({ "conversation": id, "tags": ["Done"] }),
        )
        .await;
    assert_eq!(tagged["result"]["conversation"]["tags"], json!(["done"]));
}
