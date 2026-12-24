//! `page.conversations`: the open conversations of the workspace, which the Browser tab's share
//! dialog offers to share a tab with. The core's `conversation.list` answers (the plugin holds
//! `capability:conversations.read`, which sees a conversation's header, never what is said in
//! it); this module asks for every state but `ended` and keeps each row's id and title.

use serde_json::{Value, json};

/// The core's request.
pub const LIST: &str = "conversation.list";
/// The states a conversation may be shared from: all but `ended`.
const OPEN_STATES: [&str; 4] = ["your-turn", "working", "needs-you", "done"];
/// The most rows the core answers in one request.
const MOST: u32 = 200;

/// The params of the core's request.
pub fn list_params() -> Value {
    json!({ "states": OPEN_STATES, "limit": MOST })
}

/// The tab's answer from the core's: `{ conversations: [{ id, title }] }`, in the core's order
/// (last active first). A row with no id is left out, and an ended one too, should the core
/// send it.
pub fn shape(answer: &Value) -> Value {
    let rows = answer["conversations"].as_array().map(Vec::as_slice).unwrap_or_default();
    let kept: Vec<Value> = rows
        .iter()
        .filter(|row| row["state"].as_str() != Some("ended"))
        .filter_map(|row| Some(json!({ "id": row["id"].as_str()?, "title": row["title"].as_str().unwrap_or_default() })))
        .collect();
    json!({ "conversations": kept })
}

#[cfg(test)]
#[path = "conversations_tests.rs"]
mod tests;
