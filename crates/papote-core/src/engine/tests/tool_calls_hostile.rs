//! A model that calls tools it was not given: names that are no tool, the core's owner with a
//! tool it lacks, a plugin id no plugin can have, and `papote.ask` with a malformed question.
//! Each gets an error result and the turn goes on; none shows a card.

use super::{World, ask_input, world};
use crate::conversation::TurnStatus;
use crate::message::Block;
use serde_json::{Value, json};

/// Sends a turn whose model calls `name` with `input` once, then answers; returns the call's
/// result.
fn result_of(w: &World, name: &str, input: Value) -> (String, bool) {
    w.provider.push_tool_call("toolu_h", name, input);
    w.provider.push_text("Done.");
    let run = w.send("Go");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed, "{name}");
    w.messages()
        .into_iter()
        .flat_map(|m| m.blocks)
        .find_map(|b| match b {
            Block::ToolResult {
                tool_call_id,
                content,
                is_error,
                ..
            } if tool_call_id.0 == "toolu_h" => Some((content, is_error)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no result for {name}"))
}

#[test]
fn names_that_are_no_tool_are_unknown() {
    for name in [
        "nope",
        "papote__nope",
        // Listed, deferred and doing nothing, by Claude Code's endpoint alone: not a tool.
        "papote__more_tools",
        "Bad Plugin__x",
        "__",
        "",
        "../x__y",
        "papote__",
    ] {
        let w = world();
        let (content, is_error) = result_of(&w, name, json!({}));
        assert!(is_error, "{name}: {content}");
        assert!(content.starts_with("unknown tool"), "{name}: {content}");
        assert!(w.cards().is_empty(), "{name}: no card");
    }
}

#[test]
fn a_malformed_question_is_an_error_not_a_card() {
    let mut no_options = ask_input();
    no_options["questions"][0]["options"] = json!([]);
    for input in [json!(null), json!("ask"), json!([]), json!({}), no_options] {
        let w = world();
        let (content, is_error) = result_of(&w, "papote__ask", input.clone());
        assert!(is_error, "{input}: {content}");
        assert!(w.cards().is_empty(), "{input}: no card");
    }
}
