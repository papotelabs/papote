//! The budget pool of `papote.call_agent` mode `start` and the nested runs under it: a nested
//! run's spend is in no caller's turn until it ends, yet it counts for the whole pool while it
//! runs; and the messages a parent sends a conversation it started go without a card only
//! while that conversation is on the parent's own approval level.

use super::call_agent::call;
use super::call_start::{start_call, started, started_and_done, world};
use super::send_message::{messages_of, send_card, send_to};
use crate::card::TurnCap;
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::{SettingsPatch, Turn, TurnParent, TurnStatus};
use crate::engine::start_pool::pool_cap;
use crate::fakes::block_on;
use crate::ids::{ConversationId, RunId, ToolCallId};
use crate::message::Block;
use crate::store::{ChangeSet, Store};

fn cap_steps(w: &super::World, steps: u32) {
    let cap = SettingsPatch {
        max_steps_per_turn: Some(steps),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &cap)).unwrap();
}

/// A nested run saved in `conv` under the turn `parent`, with `steps` model calls so far.
fn save_nested(
    w: &super::World,
    conv: &ConversationId,
    parent: &RunId,
    steps: u32,
    status: TurnStatus,
) -> Turn {
    let mut turn = w.turn(parent);
    turn.id = RunId::generate(w.engine.ports.ids.as_ref());
    turn.conversation_id = conv.clone();
    turn.parent = Some(TurnParent {
        turn: parent.clone(),
        tool_call: ToolCallId(format!("n-{}", turn.id)),
        agent: "helper".into(),
        outside_session: None,
    });
    turn.pool = None;
    turn.steps = steps;
    turn.cost_micros = 0;
    turn.status = status;
    let changes = ChangeSet {
        turns: vec![turn.clone()],
        ..Default::default()
    };
    block_on(w.store.commit(changes)).unwrap();
    turn
}

#[test]
fn the_nested_runs_under_way_in_the_pool_count_for_every_turn_of_it() {
    let (w, starter) = world("boss", "never");
    cap_steps(&w, 10);
    start_call(&w, "t1", "Build the docs.");
    w.provider.push_text("Started it.");
    let run = w.send("Start one.");
    let child = started(&w).pop().unwrap().id;
    let child_turn = starter.turns()[0].clone();
    let base = block_on(w.engine.pool_spend(&run, None)).unwrap().steps;
    assert!(base < 6, "the root's own steps: {base}");

    // One under way beside the root, one in the child, one that ended (in its caller's turn).
    save_nested(&w, &w.conv, &run, 4, TurnStatus::Running);
    let room = 10 - base - 4;
    let mine = save_nested(&w, &child, &child_turn, room - 1, TurnStatus::Running);
    save_nested(&w, &child, &child_turn, 50, TurnStatus::Completed);
    let spent = block_on(w.engine.pool_spend(&run, None)).unwrap();
    assert_eq!(spent.steps, 9, "base + 4 + {}", room - 1);

    // The child's nested run sees the pool's total, not its own: one more step reaches it.
    let (draw, spent) = block_on(w.engine.nested_pool(&mine)).unwrap().unwrap();
    assert_eq!((draw.root.clone(), draw.step_ceiling), (run, 10));
    assert_eq!(pool_cap(&spent, &draw), None);
    let mut held = mine;
    held.steps += 1;
    let (draw, spent) = block_on(w.engine.nested_pool(&held)).unwrap().unwrap();
    assert_eq!(spent.steps, 10, "the held turn stands for the saved one");
    assert_eq!(pool_cap(&spent, &draw), Some(TurnCap::Steps));
}

#[test]
fn a_nested_run_in_a_started_conversation_is_refused_once_the_others_spent_the_pool() {
    let (w, starter) = world("boss", "never");
    cap_steps(&w, 10);
    // The started conversation is the boss's too, which may call a nested run.
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("boss", "Ask the helper.", "start"),
    );
    w.provider.push_text("Started it.");
    let run = w.send("Start one.");
    let child = started(&w).pop().unwrap().id;
    let child_turn = starter.turns()[0].clone();
    let base = block_on(w.engine.pool_spend(&run, None)).unwrap().steps;
    // A sibling's nested run, under way, has spent what is left but the child's next step.
    save_nested(&w, &w.conv, &run, 10 - base - 1, TurnStatus::Running);

    w.provider.push_tool_call(
        "n1",
        "papote__call_agent",
        call("helper", "Think.", "nested"),
    );
    block_on(w.engine.drive(&child_turn)).unwrap();
    let refused = messages_of(&w, &child)
        .iter()
        .flat_map(|m| m.blocks.iter())
        .find_map(|b| match b {
            Block::ToolResult {
                tool_call_id,
                content,
                is_error,
                ..
            } if tool_call_id.0 == "n1" => Some((content.clone(), *is_error)),
            _ => None,
        })
        .expect("a result for the nested call");
    assert!(
        refused.1 && refused.0.contains("budget pool"),
        "{refused:?}"
    );
    assert!(
        block_on(w.store.turns(&child))
            .unwrap()
            .iter()
            .all(|t| !t.is_nested()),
        "no nested run was made"
    );
}

#[test]
fn a_message_to_a_started_conversation_on_another_level_than_the_senders_asks_first() {
    let (w, starter) = world("boss", "important-only");
    let (_, child) = started_and_done(&w, &starter);
    // The person made the child stricter than its parent since the start.
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::AskLarge),
        ..Default::default()
    };
    block_on(w.engine.choose(&child, &patch)).unwrap();

    w.provider
        .push_tool_call("s1", "papote__send_message", send_to(&child));
    let run = w.send("Ask it to rebuild the index.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting, "the card");
    let (_, action, _) = send_card(&w);
    assert!(action.starts_with("Send a message to"), "{action}");
    assert_eq!(starter.turns().len(), 1, "nothing was delivered");
}
