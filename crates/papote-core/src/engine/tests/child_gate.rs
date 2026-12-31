//! What an approval level says of the acts on a conversation the caller started (its child):
//! `conversation.child:start|send|stop|close|wait`, judged apart from the acts on any other
//! conversation, which the tools' own rows keep judging (`tool:papote.send_message`…).

use super::call_start::{
    conv_of, pending_of, start_call, started, started_and_done, world_of, world_with,
};
use super::confirm_notify::result_of;
use super::send_message::{answer, idle_target, messages_of, send_card, send_to, settle};
use super::{World, dev_scope};
use crate::approval_levels::{LevelStore, MemoryLevels};
use crate::card::CardBody;
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::ConfirmChoice;
use crate::conversation::{ConversationState, TurnStatus};
use crate::fakes::block_on;
use crate::ids::ConversationId;
use crate::permission_items::{ApprovalLevel, Item, Rule, SizeCondition, State};
use serde_json::json;
use std::sync::Arc;

/// A level `id` of the person's own with these rules (item, state), Everything else allowing.
fn mine(levels: &MemoryLevels, id: &str, rules: &[(&str, State)]) {
    let rules = rules
        .iter()
        .map(|(item, state)| Rule {
            item: Item::parse(item).unwrap(),
            size: SizeCondition::Any,
            state: *state,
            once_a_turn: false,
        })
        .collect();
    let level = ApprovalLevel {
        id: id.into(),
        name: id.into(),
        description: "For tests.".into(),
        rules,
        everything_else: State::Allow,
    };
    block_on(levels.save_level(&dev_scope(), &level)).unwrap();
}

fn id_of(child: &ConversationId) -> serde_json::Value {
    json!({ "conversation": child.to_string() })
}

/// The boss on the level `mine`, with a child it started and whose turn is over.
fn boss_with_child(
    rules: &[(&str, State)],
) -> (World, Arc<super::call_start::Starter>, ConversationId) {
    let levels = Arc::new(MemoryLevels::default());
    mine(&levels, "mine", rules);
    let (w, starter) = world_of("boss", "mine", levels, false);
    let (_, child) = started_and_done(&w, &starter);
    (w, starter, child)
}

#[test]
fn a_child_gets_a_message_with_no_card_while_any_other_conversation_still_asks() {
    // `conversation.child:*` allows; the tool's own row asks, so the level asks at all.
    let rules = [
        ("conversation.child:*", State::Allow),
        ("tool:papote.send_message", State::Ask),
    ];
    let (mut w, starter, child) = boss_with_child(&rules);
    let before = messages_of(&w, &child).len();
    w.provider
        .push_tool_call("s1", "papote__send_message", send_to(&child));
    w.provider.push_text("Sent.");
    let run = w.send("Ask it to rebuild the index.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed, "no card");
    assert!(pending_of(&w, &w.conv).is_empty());
    assert_eq!(messages_of(&w, &child).len(), before + 1);
    let turn = starter.turns().pop().expect("a turn started in the child");
    assert!(w.turn(&turn).pool.is_some(), "on the sender's budget pool");

    // Another conversation of the workspace is judged by the tool's row: the card.
    let other = idle_target(&mut w);
    w.provider
        .push_tool_call("s2", "papote__send_message", send_to(&other));
    let run = w.send("And tell the other one.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let (_, action, _) = send_card(&w);
    assert!(action.starts_with("Send a message to"), "{action}");
}

#[test]
fn a_message_to_a_child_asks_where_the_level_asks_and_a_confirmed_one_goes_on_the_pool() {
    let (w, starter, child) = boss_with_child(&[("conversation.child:send", State::Ask)]);
    let before = messages_of(&w, &child).len();
    w.provider
        .push_tool_call("s1", "papote__send_message", send_to(&child));
    w.provider.push_text("Sent.");
    let run = w.send("Ask it to rebuild the index.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let (card, ..) = send_card(&w);
    assert_eq!(
        messages_of(&w, &child).len(),
        before,
        "nothing before the answer"
    );

    settle(&w, &card, &answer(ConfirmChoice::Confirm, None));
    assert_eq!(messages_of(&w, &child).len(), before + 1);
    let turn = starter.turns().pop().expect("a turn started in the child");
    assert!(
        w.turn(&turn).pool.is_some(),
        "a child's turn draws on the pool"
    );
}

#[test]
fn a_child_on_another_level_than_the_senders_is_judged_by_the_tools_row() {
    // The sender lets children through; the child was made stricter since the start.
    let rules = [
        ("conversation.child:*", State::Allow),
        ("tool:papote.send_message", State::Ask),
    ];
    let (w, starter, child) = boss_with_child(&rules);
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::AskEvery),
        ..Default::default()
    };
    block_on(w.engine.choose(&child, &patch)).unwrap();
    let turns = starter.turns().len();
    w.provider
        .push_tool_call("s1", "papote__send_message", send_to(&child));
    let run = w.send("Ask it to rebuild the index.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting, "the card");
    send_card(&w);
    assert_eq!(starter.turns().len(), turns, "nothing was delivered");
}

#[test]
fn a_deny_of_the_child_act_refuses_it_with_no_card() {
    let rules = [
        ("conversation.child:send", State::Deny),
        ("conversation.child:close", State::Deny),
    ];
    let (w, starter, child) = boss_with_child(&rules);
    let turns = starter.turns().len();
    w.provider
        .push_tool_call("s1", "papote__send_message", send_to(&child));
    w.provider
        .push_tool_call("c1", "papote__close_conversation", id_of(&child));
    w.provider.push_text("Refused.");
    let run = w.send("Tell it, then close it.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed, "no card");
    for (call, act) in [("s1", "send"), ("c1", "close")] {
        let (text, is_error) = result_of(&w, call);
        assert!(
            is_error && text.contains(&format!("conversation.child:{act} is not allowed")),
            "{text}"
        );
    }
    assert_eq!(starter.turns().len(), turns);
    assert_eq!(conv_of(&w, &child).state, ConversationState::YourTurn);
}

#[test]
fn stop_close_and_wait_are_judged_by_their_own_act() {
    let rules = [
        ("conversation.child:stop", State::Ask),
        ("conversation.child:close", State::Ask),
        ("conversation.child:wait", State::Allow),
    ];
    let (w, _, child) = boss_with_child(&rules);
    w.provider
        .push_tool_call("w1", "papote__wait_conversation", id_of(&child));
    w.provider
        .push_tool_call("x1", "papote__stop_conversation", id_of(&child));
    let run = w.send("Check on it, then stop it.");
    let (text, is_error) = result_of(&w, "w1");
    assert!(!is_error && text.contains("is your-turn"), "{text}");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting, "stop asks");
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.tool.as_deref(), Some("papote.stop_conversation"));
    assert!(
        data.action.starts_with("Stop the conversation"),
        "{}",
        data.action
    );

    // Confirmed, it runs; the close then asks on a card of its own.
    w.provider
        .push_tool_call("c1", "papote__close_conversation", id_of(&child));
    settle(&w, &card, &answer(ConfirmChoice::Confirm, None));
    let (text, is_error) = result_of(&w, "x1");
    assert!(!is_error && text.contains("nothing to stop"), "{text}");
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.tool.as_deref(), Some("papote.close_conversation"));
    assert_eq!(conv_of(&w, &child).state, ConversationState::YourTurn);
    w.provider.push_text("Left it open.");
    settle(&w, &card, &answer(ConfirmChoice::Decline, Some("not yet")));
    assert_eq!(conv_of(&w, &child).state, ConversationState::YourTurn);
}

#[test]
fn a_conversation_that_is_not_a_child_is_refused_before_any_card() {
    // Even where the child acts ask: no card for what cannot run.
    let rules = [("conversation.child:stop", State::Ask)];
    let (mut w, _, _) = boss_with_child(&rules);
    let other = idle_target(&mut w);
    w.provider
        .push_tool_call("x1", "papote__stop_conversation", id_of(&other));
    w.provider.push_text("Refused.");
    let run = w.send("Stop the other one.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let (text, is_error) = result_of(&w, "x1");
    assert!(is_error && text.contains("you did not start"), "{text}");
}

#[test]
fn start_is_judged_by_its_child_act_and_an_agent_call_deny_still_refuses_it() {
    for (rules, card) in [
        (vec![("conversation.child:start", State::Ask)], true),
        // `agent.call:*` asks about the other ways to call an agent, not about a start.
        (vec![("agent.call:*", State::Ask)], false),
    ] {
        let levels = Arc::new(MemoryLevels::default());
        mine(&levels, "mine", &rules);
        let (w, starter) = world_of("boss", "mine", levels, false);
        start_call(&w, "t1", "Build the docs.");
        w.provider.push_text("Started it.");
        let run = w.send("Get the docs built in the background.");
        let waiting = w.turn(&run).status == TurnStatus::Waiting;
        assert_eq!(waiting, card, "{rules:?}");
        assert_eq!(started(&w).len(), usize::from(!card), "{rules:?}");
        assert_eq!(starter.turns().len(), usize::from(!card), "{rules:?}");
    }

    let rules = [
        ("conversation.child:start", State::Allow),
        ("agent.call:start:*", State::Deny),
    ];
    let levels = Arc::new(MemoryLevels::default());
    mine(&levels, "mine", &rules);
    let (w, starter) = world_of("boss", "mine", levels, false);
    start_call(&w, "t1", "Build the docs.");
    w.provider.push_text("Refused.");
    w.send("Get the docs built in the background.");
    let (text, is_error) = result_of(&w, "t1");
    assert!(
        is_error && text.contains("refused by the agent's approval level"),
        "{text}"
    );
    assert!(started(&w).is_empty() && starter.turns().is_empty());

    let levels = Arc::new(MemoryLevels::default());
    mine(
        &levels,
        "mine",
        &[("conversation.child:start", State::Deny)],
    );
    let (w, starter) = world_of("boss", "mine", levels, false);
    start_call(&w, "t1", "Build the docs.");
    w.provider.push_text("Refused.");
    w.send("Get the docs built in the background.");
    let (text, is_error) = result_of(&w, "t1");
    assert!(is_error && text.contains("not allowed here"), "{text}");
    assert!(started(&w).is_empty() && starter.turns().is_empty());
    assert!(pending_of(&w, &w.conv).is_empty(), "refused with no card");
}

#[test]
fn never_ask_lets_every_child_act_through_and_always_deny_still_refuses() {
    let (w, starter) = world_of("boss", "never", Arc::new(MemoryLevels::default()), false);
    let (_, child) = started_and_done(&w, &starter);
    w.provider
        .push_tool_call("s1", "papote__send_message", send_to(&child));
    w.provider
        .push_tool_call("x1", "papote__stop_conversation", id_of(&child));
    w.provider.push_text("Done.");
    let run = w.send("Tell it, then stop it.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed, "no card");
    assert!(pending_of(&w, &w.conv).is_empty());
    assert!(!result_of(&w, "s1").1 && !result_of(&w, "x1").1);

    // The workspace's Always deny list refuses on every level, Never ask included.
    let levels = Arc::new(MemoryLevels::default());
    let denied: Vec<Item> = ["conversation.child:send", "conversation.child:start"]
        .map(|i| Item::parse(i).unwrap())
        .into();
    block_on(levels.save_always_deny(&dev_scope(), &denied)).unwrap();
    let (w, starter) = world_with("boss", "never", levels, Default::default());
    start_call(&w, "t1", "Build the docs.");
    w.provider.push_text("Refused.");
    w.send("Get the docs built in the background.");
    let (text, is_error) = result_of(&w, "t1");
    assert!(is_error && text.contains("not allowed here"), "{text}");
    assert!(started(&w).is_empty() && starter.turns().is_empty());
}

#[test]
fn a_send_to_a_child_is_refused_by_always_deny_on_never_ask() {
    let levels = Arc::new(MemoryLevels::default());
    let denied = [Item::parse("conversation.child:send").unwrap()];
    block_on(levels.save_always_deny(&dev_scope(), &denied)).unwrap();
    let (w, starter) = world_of("boss", "never", levels, false);
    let (_, child) = started_and_done(&w, &starter);
    let turns = starter.turns().len();
    w.provider
        .push_tool_call("s1", "papote__send_message", send_to(&child));
    w.provider.push_text("Refused.");
    w.send("Tell it.");
    let (text, is_error) = result_of(&w, "s1");
    assert!(
        is_error && text.contains("conversation.child:send is not allowed"),
        "{text}"
    );
    assert_eq!(starter.turns().len(), turns);
}
