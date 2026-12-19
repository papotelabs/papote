//! The core's tools over the socket: `papote.confirm` (its card, `card.answer`, the resumed
//! turn), `papote.notify` (a card that waits for nobody, and its button pressed), and
//! `papote.tag`, `papote.rename`, `papote.close` on the conversation's header.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::{Value, json};

/// The card set last in `patches`.
fn card_of(patches: &[Value]) -> Value {
    patches
        .iter()
        .flat_map(|p| p["ops"].as_array().cloned().unwrap_or_default())
        .rfind(|op| op["path"][0] == "cards")
        .unwrap()["value"]
        .clone()
}

async fn conversation(c: &mut Client) -> (String, String) {
    c.call("hello", json!({ "api": 1 })).await;
    let id = c.create().await;
    let topic = format!("conversation/{id}");
    c.call("sub", json!({ "topic": topic })).await;
    (id, topic)
}

#[tokio::test]
async fn confirm_waits_for_the_answer_and_a_decline_is_its_result() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    let (id, topic) = conversation(&mut c).await;
    // Only most important, the default, lets papote.confirm through: a level that asks more.
    let choice = json!({ "conversation": id, "choice": { "approvalMode": "ask-large" } });
    c.call("conversation.choose", choice).await;
    provider.push_tool_call(
        "toolu_1",
        "papote__confirm",
        json!({ "action": "Force-push main", "details": "origin/main", "why": "hard-to-undo" }),
    );
    provider.push_text("I will not.");
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Push it." }),
    )
    .await;

    let mut seq = 0;
    let waiting = c
        .patches_until(&topic, &mut seq, |op| sets_state(op, "needs-you"))
        .await;
    let card = card_of(&waiting);
    assert_eq!(card["kind"], "confirmation");
    assert_eq!(card["status"], "pending");
    assert_eq!(card["data"]["why"], "hard-to-undo");

    let answer = json!({ "card": card["id"], "answer": { "kind": "confirmation",
        "choice": "decline", "reason": "Not on main" } });
    let answered = c.call("card.answer", answer).await;
    assert!(answered["result"]["resumed"].is_string(), "{answered}");
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;

    let request = provider.requests().pop().unwrap();
    let result = &request.messages.last().unwrap().blocks[0];
    let result = serde_json::to_value(result).unwrap();
    assert_eq!(result["content"], "Declined by the person: Not on main.");
    assert_eq!(result["isError"], false);
    let fresh = c.call("sub", json!({ "topic": topic })).await;
    let card = &fresh["result"]["snapshot"]["cards"][card["id"].as_str().unwrap()];
    assert_eq!(card["status"], "declined");
    assert_eq!(
        card["outcome"],
        json!({ "decision": "declined", "reason": "Not on main" })
    );
}

#[tokio::test]
async fn notify_tag_rename_and_close_over_the_socket() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    let (id, topic) = conversation(&mut c).await;
    provider.push_tool_call(
        "toolu_1",
        "papote__notify",
        json!({ "title": "Build done", "action": { "label": "Open", "link": "/w/default" } }),
    );
    provider.push_tool_call("toolu_2", "papote__tag", json!({ "add": ["Build"] }));
    provider.push_tool_call(
        "toolu_3",
        "papote__rename",
        json!({ "title": "Nightly build" }),
    );
    provider.push_tool_call("toolu_4", "papote__close", json!({}));
    provider.push_text("Closing.");
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Build it." }),
    )
    .await;

    let mut seq = 0;
    let all = c
        .patches_until(&topic, &mut seq, |op| sets_state(op, "ended"))
        .await;
    let card = card_of(&all);
    assert_eq!(card["kind"], "notification");
    assert_eq!(card["status"], Value::Null);
    assert_eq!(card["fallback"], "Build done");

    let pressed = c
        .call(
            "card.answer",
            json!({ "card": card["id"], "answer": { "kind": "notification" } }),
        )
        .await;
    assert_eq!(pressed["result"]["resumed"], Value::Null, "{pressed}");

    let fresh = c.call("sub", json!({ "topic": topic })).await["result"]["snapshot"].clone();
    let header = &fresh["conversation"];
    assert_eq!(header["state"], "ended");
    assert_eq!(header["tags"], json!(["build"]));
    assert_eq!(header["title"], "Nightly build");
    assert_eq!(
        fresh["cards"][card["id"].as_str().unwrap()]["outcome"],
        json!({ "pressed": true })
    );
    let again = c
        .call(
            "conversation.send",
            json!({ "conversation": id, "text": "More?" }),
        )
        .await;
    assert_eq!(again["error"]["code"], -32002, "{again}");
}
