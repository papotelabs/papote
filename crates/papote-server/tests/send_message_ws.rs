//! `papote.send_message` over the socket: the person adds the tool to a conversation (it is
//! offered by name only), the agent's call waits on its card, and once confirmed the server
//! drives the turn the message starts in the other conversation, which no request started.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::{Value, json};

/// Messages of a snapshot, oldest first.
fn messages(snapshot: &Value) -> Vec<Value> {
    let mut list: Vec<Value> = snapshot["messages"]
        .as_object()
        .unwrap()
        .values()
        .cloned()
        .collect();
    list.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    list
}

#[tokio::test]
async fn a_confirmed_message_starts_a_turn_the_server_drives_in_the_other_conversation() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let from = c.create().await;
    let to = c.create().await;
    let listed = c
        .call("conversation.tools", json!({ "conversation": from }))
        .await;
    let offered = |tools: &Value| {
        tools["result"]["offered"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "papote.send_message")
    };
    assert!(!offered(&listed), "not offered until named: {listed}");
    let set = c
        .call(
            "conversation.setTools",
            json!({ "conversation": from, "add": ["papote.send_message"] }),
        )
        .await;
    assert!(offered(&set), "{set}");

    let (from_topic, to_topic) = (format!("conversation/{from}"), format!("conversation/{to}"));
    let mut from_seq = c.resub(&from_topic).await["seq"].as_u64().unwrap();
    let mut to_seq = c.resub(&to_topic).await["seq"].as_u64().unwrap();
    provider.push_tool_call(
        "toolu_1",
        "papote__send_message",
        json!({ "conversation": to, "message": "Please rebuild the index." }),
    );
    // One answer for each conversation's next step, whichever asks first.
    provider.push_text("Done.");
    provider.push_text("Done.");
    c.call(
        "conversation.send",
        json!({ "conversation": from, "text": "Tell the other one." }),
    )
    .await;

    let waiting = c
        .patches_until(&from_topic, &mut from_seq, |op| sets_state(op, "needs-you"))
        .await;
    let card = waiting
        .iter()
        .flat_map(|p| p["ops"].as_array().cloned().unwrap_or_default())
        .rfind(|op| op["path"][0] == "cards")
        .unwrap()["value"]
        .clone();
    assert_eq!(card["kind"], "confirmation");
    assert_eq!(card["data"]["tool"], "papote.send_message");
    let details = card["data"]["details"].as_str().unwrap();
    assert!(details.contains("Please rebuild the index."), "{details}");
    assert!(details.contains(&to), "{details}");

    let answer = json!({ "card": card["id"], "answer": { "kind": "confirmation",
        "choice": "confirm" } });
    let answered = c.call("card.answer", answer).await;
    assert!(answered["result"]["resumed"].is_string(), "{answered}");

    // The other conversation's turn runs to its end: the server drives it.
    c.patches_until(&to_topic, &mut to_seq, |op| sets_state(op, "your-turn"))
        .await;
    let there = c.resub(&to_topic).await;
    let list = messages(&there["snapshot"]);
    assert_eq!(list.len(), 2, "{list:?}");
    assert_eq!(list[0]["role"], "user");
    let text = list[0]["blocks"][0]["text"].as_str().unwrap();
    let open = format!(
        "[message from another conversation: sent by the agent assistant of the conversation \
         \"Tell the other one\" ({from}) with papote.send_message."
    );
    assert!(text.starts_with(&open), "{text}");
    assert!(text.contains("\nPlease rebuild the index.\n"), "{text}");
    assert_eq!(list[1]["role"], "assistant");
    assert_eq!(list[1]["blocks"][0]["text"], "Done.");
    assert_eq!(
        there["snapshot"]["conversation"]["title"], "Please rebuild the index",
        "titled from the message, not from its marker"
    );

    // The sender got its result and finished its own turn.
    let here = c.resub(&from_topic).await;
    if here["snapshot"]["conversation"]["state"] != "your-turn" {
        let mut seq = here["seq"].as_u64().unwrap();
        c.patches_until(&from_topic, &mut seq, |op| sets_state(op, "your-turn"))
            .await;
    }
    let here = c.resub(&from_topic).await;
    let results: Vec<Value> = messages(&here["snapshot"])
        .into_iter()
        .filter(|m| m["role"] == "tool")
        .collect();
    let result = results[0]["blocks"][0]["content"].as_str().unwrap();
    assert!(
        result.contains("it was idle, so the message started a turn there"),
        "{result}"
    );
}

#[tokio::test]
async fn with_wait_the_call_returns_the_answer_of_the_turn_the_server_drove_there() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let from = c.create().await;
    let to = c.create().await;
    c.call(
        "conversation.setTools",
        json!({ "conversation": from, "add": ["papote.send_message"] }),
    )
    .await;
    let from_topic = format!("conversation/{from}");
    let mut from_seq = c.resub(&from_topic).await["seq"].as_u64().unwrap();
    provider.push_tool_call(
        "toolu_1",
        "papote__send_message",
        json!({ "conversation": to, "message": "How many pages?", "wait": true }),
    );
    // The turn there answers first: the sender waits for it.
    provider.push_text("42 pages.");
    provider.push_text("Thanks.");
    c.call(
        "conversation.send",
        json!({ "conversation": from, "text": "Ask the other one." }),
    )
    .await;
    let waiting = c
        .patches_until(&from_topic, &mut from_seq, |op| sets_state(op, "needs-you"))
        .await;
    let card = waiting
        .iter()
        .flat_map(|p| p["ops"].as_array().cloned().unwrap_or_default())
        .rfind(|op| op["path"][0] == "cards")
        .unwrap()["value"]
        .clone();
    let details = card["data"]["details"].as_str().unwrap();
    assert!(
        details.contains("The sending agent waits for the answer"),
        "{details}"
    );
    let answer = json!({ "card": card["id"], "answer": { "kind": "confirmation",
        "choice": "confirm" } });
    c.call("card.answer", answer).await;
    c.patches_until(&from_topic, &mut from_seq, |op| sets_state(op, "your-turn"))
        .await;

    let here = c.resub(&from_topic).await;
    let list = messages(&here["snapshot"]);
    let result = list.iter().find(|m| m["role"] == "tool").unwrap()["blocks"][0]["content"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        result.contains("[answer from another conversation: the last message the agent"),
        "{result}"
    );
    assert!(
        result.ends_with("]\n42 pages.\n[end of answer from another conversation]"),
        "{result}"
    );
    assert_eq!(list.last().unwrap()["blocks"][0]["text"], "Thanks.");
}
