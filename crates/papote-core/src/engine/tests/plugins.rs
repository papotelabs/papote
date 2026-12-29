//! Plugin tools: offered to the model with wire names, called through the host, their card
//! saved with the result.

use super::{both, world};
use crate::card::{CardBody, PluginCard};
use crate::conversation::{ConversationState, TurnStatus};
use crate::fakes::block_on;
use crate::history::STOPPED;
use crate::ids::ToolCallId;
use crate::message::{Block, MessageStatus, Role};
use crate::plugin::PluginError;
use crate::plugin::mcp::{ToolCard, ToolOutcome};
use crate::provider::ToolSpec;
use crate::tools::core_tools_for;
use crate::view::PatchOp;
use serde_json::json;

fn dice_tool() -> ToolSpec {
    ToolSpec {
        name: "demo__roll_dice".into(),
        description: "Rolls dice.".into(),
        input_schema: json!({ "type": "object" }),
    }
}

#[test]
fn a_plugin_tool_runs_and_its_card_is_saved() {
    let w = world();
    w.plugins.set_tools(vec![dice_tool()]);
    w.plugins.push(Ok(ToolOutcome {
        content: "Rolled 2d6: 3, 5 (total 8).".into(),
        is_error: false,
        card: Some(ToolCard {
            card: PluginCard {
                kind: "dice".into(),
                data: json!({ "rolls": [3, 5], "total": 8 }),
            },
            fallback: "Dice: 3, 5".into(),
        }),
        secret_store_locked: false,
        images: Vec::new(),
    }));
    w.provider
        .push_tool_call("toolu_1", "demo__roll_dice", json!({ "count": 2 }));
    w.provider.push_text("You rolled 8.");
    let run = w.send("Roll two dice.");

    let req = &w.provider.requests()[0];
    let names: Vec<&str> = req.tools.iter().map(|t| t.name.as_str()).collect();
    let mut expected: Vec<String> = core_tools_for(true)
        .into_iter()
        .map(|t| t.name)
        // Offered only by an engine with link ports, which this one has not.
        .filter(|n| n != "papote__link_mcp")
        // Offered by name only (edit_conversation, set_conversation_state,
        // delete_conversation): the Assistant's file names none.
        .filter(|n| !crate::tools::BY_NAME_ONLY.contains(&crate::tools::dotted_name(n).as_str()))
        .collect();
    expected.push("demo__roll_dice".into());
    assert_eq!(names, expected);
    assert_eq!(
        w.plugins.calls(),
        [("demo".into(), "roll_dice".into(), json!({ "count": 2 }))]
    );
    // Made for this conversation, so the host can act for it (Browser plugin decision 14).
    assert_eq!(
        w.plugins.tool_conversations(),
        std::slice::from_ref(&w.conv)
    );

    let msgs = w.messages();
    let Block::ToolCall { name, .. } = &msgs[1].blocks[0] else {
        panic!("{:?}", msgs[1]);
    };
    assert_eq!(name, "demo.roll_dice");
    assert_eq!(msgs[2].role, Role::Tool);
    assert!(matches!(&msgs[2].blocks[0],
        Block::ToolResult { content, is_error: false, .. } if content.starts_with("Rolled")));

    let cards = w.cards();
    assert_eq!(cards.len(), 1);
    let card = &cards[0];
    assert_eq!(card.owner, "demo");
    assert_eq!(card.status, None, "a plugin card waits for nobody");
    assert_eq!(
        card.tool_call_id.as_ref().map(|c| c.0.as_str()),
        Some("toolu_1")
    );
    assert_eq!(card.fallback, "Dice: 3, 5");
    assert!(matches!(&card.body, CardBody::Plugin(p) if p.kind == "dice" && p.data["total"] == 8));
    let published = w.sink.ops().into_iter().any(|(_, op)| {
        matches!(op, PatchOp::Set { ref path, ref value } if path.len() == 2 && value["owner"] == "demo")
    });
    assert!(published, "the card is published on the conversation");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
}

#[test]
fn a_failing_plugin_gives_an_error_result_and_the_turn_goes_on() {
    let w = world();
    w.plugins.set_tools(vec![dice_tool()]);
    w.plugins.push(Err(PluginError::Unavailable(
        "demo exited with code 1".into(),
    )));
    w.provider
        .push_tool_call("toolu_1", "demo__roll_dice", json!({}));
    w.provider.push_text("The plugin failed.");
    let run = w.send("Roll.");

    let msgs = w.messages();
    assert!(matches!(&msgs[2].blocks[0],
        Block::ToolResult { content, is_error: true, .. } if content.contains("exited")));
    assert!(w.cards().is_empty());
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn unknown_plugins_and_core_tools_are_errors() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__nothing", json!({}));
    w.provider.push_tool_call("toolu_2", "Bad__x", json!({}));
    w.provider.push_text("ok");
    w.send("Go.");
    let msgs = w.messages();
    assert!(matches!(&msgs[2].blocks[0],
        Block::ToolResult { content, is_error: true, .. } if content.contains("unknown tool")));
    assert!(matches!(&msgs[4].blocks[0],
        Block::ToolResult { content, is_error: true, .. } if content.contains("unknown tool")));
    assert!(w.plugins.calls().is_empty());
}

#[test]
fn stop_during_a_hanging_tool_call_ends_the_turn_at_once() {
    let w = world();
    w.plugins.set_tools(vec![dice_tool()]);
    w.plugins.hang_next();
    w.provider
        .push_tool_call("toolu_1", "demo__roll_dice", json!({ "count": 2 }));
    let run = block_on(w.engine.send(&w.conv, "Roll two dice.")).unwrap();

    // The turn reaches the tool call, which never answers; the stop ends it anyway.
    let (driven, stopped) = both(w.engine.drive(&run), w.engine.stop(&w.conv));
    driven.unwrap();
    assert_eq!(stopped.unwrap(), Some(run.clone()));
    assert_eq!(w.plugins.calls().len(), 1, "the call was made");
    assert_eq!(w.plugins.cancelled(), 1, "the call was dropped: cancelled");

    let msgs = w.messages();
    assert_eq!(msgs[1].role, Role::Assistant);
    assert_eq!(msgs[1].status, MessageStatus::Complete);
    let tool = msgs.last().unwrap();
    assert_eq!(tool.role, Role::Tool);
    assert_eq!(
        tool.blocks,
        vec![Block::ToolResult {
            tool_call_id: ToolCallId("toolu_1".into()),
            content: STOPPED.into(),
            is_error: true,
            command: None,
            failure: None,
            images: Vec::new(),
        }]
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
    assert_eq!(
        w.provider.requests().len(),
        1,
        "no model call after the stop"
    );
    assert!(w.cards().is_empty());
}

#[test]
fn a_failed_plugin_tool_that_met_the_locked_store_is_marked() {
    let w = world();
    w.plugins.set_tools(vec![dice_tool()]);
    let outcome = |is_error| ToolOutcome {
        content: "cannot reach the dice server".into(),
        is_error,
        card: None,
        secret_store_locked: true,
        images: Vec::new(),
    };
    w.plugins.push(Ok(outcome(true)));
    w.plugins.push(Ok(outcome(false)));
    w.provider
        .push_tool_call("toolu_1", "demo__roll_dice", json!({}));
    w.provider
        .push_tool_call("toolu_2", "demo__roll_dice", json!({}));
    w.provider.push_text("Done.");
    w.send("Roll twice.");
    assert_eq!(
        super::confirm_notify::failure_of(&w, "toolu_1"),
        Some(crate::message::ToolFailure::SecretStoreLocked)
    );
    // A call that succeeded anyway is no failure.
    assert_eq!(super::confirm_notify::failure_of(&w, "toolu_2"), None);
}
