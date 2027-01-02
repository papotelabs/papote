//! Conversations outside any workspace: created without one, run with the core's tools and the
//! default cap, listed on `conversations`, and moved one way into a workspace.

use super::{World, ask_input, world};
use crate::conversation::{ConversationState, SettingsPatch, WorkspaceSettings};
use crate::engine::{DEFAULT_SYSTEM_PROMPT, EngineError};
use crate::fakes::block_on;
use crate::ids::WorkspaceSlug;
use crate::message::Block;
use crate::provider::ToolSpec;
use crate::tools::core_tools_for;
use crate::view::{PatchOp, Topic};
use serde_json::json;

fn dice_tool() -> ToolSpec {
    ToolSpec::new(
        "demo__roll_dice",
        "Rolls dice.",
        json!({ "type": "object" }),
    )
}

/// A world whose conversation is outside any workspace (the workspace `dev` still exists).
fn home_world() -> World {
    let w = world();
    let conv = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    World { conv, ..w }
}

/// Topics a `set` of the conversation's header was published on.
fn header_topics(w: &World) -> Vec<Topic> {
    let key = w.conv.to_string();
    w.sink
        .ops()
        .into_iter()
        .filter(|(_, op)| match op {
            PatchOp::Set { path, .. } => path.iter().any(|s| *s == key.as_str().into()),
            PatchOp::Append { .. } => false,
        })
        .map(|(t, _)| t)
        .collect()
}

#[test]
fn create_without_a_workspace_belongs_to_none_and_is_listed() {
    let w = home_world();
    let conv = w.conversation();
    assert_eq!(conv.workspace, None);
    assert_eq!(conv.state, ConversationState::YourTurn);
    assert_eq!(conv.model, "fake-model");
    let topics = header_topics(&w);
    assert!(topics.contains(&Topic::Conversations));
    assert!(!topics.iter().any(|t| matches!(t, Topic::Workspace(_))));

    let all = block_on(w.engine.conversations_snapshot()).unwrap();
    assert_eq!(all.conversations.len(), 2, "the dev one and this one");
    assert_eq!(all.conversations[&w.conv].as_ref().unwrap().workspace, None);
    let dev = block_on(w.engine.workspace_snapshot(&w.slug)).unwrap();
    assert!(!dev.conversations.contains_key(&w.conv));
    let json = serde_json::to_value(&conv).unwrap();
    assert_eq!(json["workspace"], serde_json::Value::Null);
}

#[test]
fn create_in_an_unknown_workspace_is_not_found() {
    let w = world();
    let nope = WorkspaceSlug::parse("nope").unwrap();
    let err = block_on(
        w.engine
            .create_conversation(Some(&nope), &Default::default()),
    )
    .unwrap_err();
    assert!(matches!(err, EngineError::NotFound { .. }), "{err:?}");
}

#[test]
fn outside_a_workspace_the_step_offers_core_tools_only_on_the_home_file_and_default_cap() {
    let w = home_world();
    w.plugins.set_tools(vec![dice_tool()]);
    // The workspace's own cap must not apply to a conversation outside it.
    let patch = SettingsPatch {
        max_steps_per_turn: Some(1),
        max_cost_per_turn: None,
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &patch)).unwrap();
    w.provider.push_text("Hello.");
    let run = w.send("Hi");

    let req = &w.provider.requests()[0];
    let names: Vec<&str> = req.tools.iter().map(|t| t.name.as_str()).collect();
    let core: Vec<String> = core_tools_for(false).into_iter().map(|t| t.name).collect();
    assert_eq!(names, core);
    assert!(!names.contains(&"papote__propose_plugin"));
    // Papote's rules written for what Home offers, then layer 4: the body of the Assistant's
    // Home file, in place of the Assistant's own. No workspace, so no layers 2 and 3.
    let home = &crate::agents::home().body;
    let offered = core_tools_for(false)
        .into_iter()
        .map(|t| crate::tools::dotted_name(&t.name));
    let rules = crate::conditions::render(
        DEFAULT_SYSTEM_PROMPT,
        &crate::conditions::Setup::offering(offered),
    );
    assert_eq!(
        req.system,
        format!(
            "{rules}

## Your own instructions
{home}"
        )
    );
    // Nothing Home's agent needs is lost: its settings tool reads what is set; there is no
    // papote__request_tool there to be told of, and no Permissions section.
    assert!(
        rules.starts_with("You are working with one person."),
        "{rules}"
    );
    assert!(rules.contains("their setup is at fault"), "{rules}");
    // Git's rule on pulling is the Git plugin's to say, and Home has no plugin.
    assert!(!rules.contains("pull or update a branch"), "{rules}");
    assert!(!rules.contains("papote__request_tool"), "{rules}");
    assert!(!rules.contains("<!--"), "{rules}");
    assert!(!req.system.contains("## Permissions"));
    assert!(home.contains("papote__create_workspace"));
    // To the person it is the Assistant still: the stored agent, and the chip's one entry.
    assert_eq!(w.conversation().agent, "assistant");
    let chip = block_on(w.engine.choice_options_in(None)).unwrap();
    let chip: Vec<(&str, &str)> = (chip.agents.iter())
        .map(|a| (a.name.as_str(), a.label.as_str()))
        .collect();
    assert_eq!(chip, [("assistant", "Assistant")]);
    let turn = w.turn(&run);
    assert_eq!(
        turn.step_allowance,
        WorkspaceSettings::default().max_steps_per_turn
    );
    assert_eq!(turn.cost_allowance_micros, 0, "no cost cap by default");
}

#[test]
fn a_plugin_tool_call_outside_a_workspace_is_refused() {
    let w = home_world();
    w.plugins.set_tools(vec![dice_tool()]);
    w.provider
        .push_tool_call("toolu_1", "demo__roll_dice", json!({}));
    w.provider.push_text("No dice.");
    w.send("Roll");

    assert!(w.plugins.calls().is_empty(), "the host is never called");
    let result = w
        .messages()
        .into_iter()
        .flat_map(|m| m.blocks)
        .find_map(|b| match b {
            Block::ToolResult {
                content, is_error, ..
            } => Some((content, is_error)),
            _ => None,
        })
        .unwrap();
    assert!(result.1);
    assert!(
        result.0.contains("no plugins outside a workspace"),
        "{result:?}"
    );
}

#[test]
fn move_carries_everything_over_and_the_workspace_applies_from_the_next_step() {
    let w = home_world();
    w.provider.push_text("Hello.");
    w.send("Hi");
    let before = w.conversation();
    let messages = w.messages();

    let moved = block_on(w.engine.move_conversation(&w.conv, &w.slug)).unwrap();
    assert_eq!(moved.workspace.as_ref(), Some(&w.slug));
    assert_eq!(
        (&moved.id, &moved.title, &moved.model, moved.cost_micros),
        (&before.id, &before.title, &before.model, before.cost_micros)
    );
    assert_eq!(w.conversation(), moved);
    assert_eq!(w.messages(), messages);
    let topics = header_topics(&w);
    assert!(topics.contains(&Topic::Workspace(w.slug.clone())));
    let dev = block_on(w.engine.workspace_snapshot(&w.slug)).unwrap();
    assert!(dev.conversations.contains_key(&w.conv));

    w.plugins.set_tools(vec![dice_tool()]);
    w.provider.push_text("Now with plugins.");
    w.send("Again");
    let req = w.provider.requests().pop().unwrap();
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
    // The Home file ran the turn before the move; the Assistant's own runs the one after.
    let home = &crate::agents::home().body;
    let assistant = &crate::agents::assistant().body;
    let before = &w.provider.requests()[0].system;
    assert!(before.ends_with(&format!("## Your own instructions\n{home}")));
    assert!(!req.system.contains(home.as_str()));
    assert!(
        req.system
            .ends_with(&format!("## Your own instructions\n{assistant}")),
        "{}",
        req.system
    );
}

#[test]
fn move_is_one_way() {
    let w = world();
    let other = WorkspaceSlug::parse("other").unwrap();
    block_on(w.engine.create_workspace("Other", None)).unwrap();
    let err = block_on(w.engine.move_conversation(&w.conv, &other)).unwrap_err();
    assert!(matches!(err, EngineError::Conflict(_)), "{err:?}");
    let err = block_on(w.engine.move_conversation(&w.conv, &w.slug)).unwrap_err();
    assert!(matches!(err, EngineError::Conflict(_)), "{err:?}");
}

#[test]
fn move_needs_a_known_conversation_and_workspace() {
    let w = home_world();
    let nope = WorkspaceSlug::parse("nope").unwrap();
    let err = block_on(w.engine.move_conversation(&w.conv, &nope)).unwrap_err();
    assert!(matches!(err, EngineError::NotFound { .. }), "{err:?}");
    assert_eq!(w.conversation().workspace, None);

    let ghost = crate::ids::ConversationId::parse("c_00000000000000000000000099").unwrap();
    let err = block_on(w.engine.move_conversation(&ghost, &w.slug)).unwrap_err();
    assert!(matches!(err, EngineError::NotFound { .. }), "{err:?}");
}

#[test]
fn an_ended_conversation_is_reopened_before_it_moves() {
    let w = home_world();
    block_on(w.engine.set_state(&w.conv, ConversationState::Ended)).unwrap();
    let err = block_on(w.engine.move_conversation(&w.conv, &w.slug)).unwrap_err();
    assert!(matches!(err, EngineError::Ended), "{err:?}");
    assert!(err.to_string().contains("reopen it first"), "{err}");
    block_on(w.engine.set_state(&w.conv, ConversationState::YourTurn)).unwrap();
    block_on(w.engine.move_conversation(&w.conv, &w.slug)).unwrap();
    assert_eq!(w.conversation().workspace, Some(w.slug.clone()));
}

#[test]
fn move_is_refused_while_a_card_waits_and_while_busy() {
    let w = home_world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.send("Pick a database");
    assert_eq!(w.conversation().state, ConversationState::NeedsYou);
    let err = block_on(w.engine.move_conversation(&w.conv, &w.slug)).unwrap_err();
    assert!(matches!(err, EngineError::Conflict(_)), "{err:?}");

    let w = home_world();
    let held = w.engine.hold(&w.conv).unwrap();
    let err = block_on(w.engine.move_conversation(&w.conv, &w.slug)).unwrap_err();
    assert_eq!(err, EngineError::Busy);
    drop(held);
    block_on(w.engine.move_conversation(&w.conv, &w.slug)).unwrap();
}
