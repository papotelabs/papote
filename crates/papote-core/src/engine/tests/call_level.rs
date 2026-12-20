//! `papote.call_agent` never changes the approval level: the called agent brings its own model
//! and effort, and gets its caller's level, whatever level its Settings default or the
//! workspace's general default names, stricter or more lenient. So for a nested run, a handoff
//! and the conversation `new` prepares.

use super::World;
use super::call_agent::{call, nested, world_with_helper};
use super::confirm_notify::result_of;
use crate::agent_default::AgentDefault;
use crate::approval_levels::{LevelStore, MemoryLevels};
use crate::card::CardAnswer;
use crate::choice::{ApprovalMode, ChoicePatch, Effort};
use crate::confirm::ConfirmChoice;
use crate::conversation::{Conversation, TurnStatus};
use crate::fakes::block_on;
use crate::permission_items::{ApprovalLevel, State};
use crate::store::Store;
use serde_json::{Value, json};
use std::sync::Arc;

fn default(v: Value) -> AgentDefault {
    serde_json::from_value(v).unwrap()
}

/// The caller asks, in call `id`, for a new conversation with the reviewer: the call's result.
fn ask_for_reviewer(w: &World, id: &str) -> (String, bool) {
    w.provider.push_tool_call(
        id,
        "papote__call_agent",
        call("reviewer", "Review main.rs.", "new"),
    );
    w.provider.push_text("Told the person.");
    w.send("Have someone review main.rs.");
    result_of(w, id)
}

/// The conversations prepared for the reviewer.
fn for_reviewer(w: &World) -> Vec<Conversation> {
    block_on(w.store.conversations(&w.slug))
        .unwrap()
        .into_iter()
        .filter(|c| c.id != w.conv && c.agent == "reviewer")
        .collect()
}

#[test]
fn new_gives_the_callers_level_not_the_one_of_the_called_agents_default() {
    let w = world_with_helper(false);
    let stricter = default(json!({
        "provider": "fake", "model": "fake-small", "effort": "low", "approvalMode": "ask-every"
    }));
    block_on(
        w.engine
            .set_agent_default(&w.slug, "reviewer", Some(stricter)),
    )
    .unwrap();

    let (text, is_error) = ask_for_reviewer(&w, "t1");
    assert!(!is_error, "{text}");
    let prepared = for_reviewer(&w).pop().expect("a conversation");
    assert_eq!(prepared.approval_mode, ApprovalMode::Never, "the caller's");
    assert_eq!(
        (prepared.model.as_str(), prepared.effort),
        ("fake-small", Some(Effort::Low)),
        "the model and effort of the reviewer's default"
    );
    assert!(
        !prepared.model_chosen && !prepared.effort_chosen,
        "nothing here is the person's own choice: a switch of agent still resolves them"
    );
}

#[test]
fn new_gives_the_callers_level_not_the_one_of_the_general_default() {
    // The caller asks (Only most important); the workspace's default would never ask.
    let w = world_with_helper(true);
    let lenient = default(json!({ "effort": "low", "approvalMode": "never" }));
    block_on(w.engine.set_general_agent_default(&w.slug, Some(lenient))).unwrap();

    let (text, is_error) = ask_for_reviewer(&w, "t1");
    assert!(!is_error, "{text}");
    let prepared = for_reviewer(&w).pop().expect("a conversation");
    assert_eq!(prepared.approval_mode, ApprovalMode::ImportantOnly);
    assert_eq!(
        (prepared.model.as_str(), prepared.effort),
        ("fake-model", Some(Effort::High)),
        "the reviewer file's model and effort, over the general default's"
    );
}

#[test]
fn new_gives_a_level_of_the_persons_own_and_fails_once_that_level_is_gone() {
    let mut w = world_with_helper(false);
    let levels = Arc::new(MemoryLevels::default());
    let mine = ApprovalLevel {
        id: "mine".into(),
        name: "Mine".into(),
        description: "For tests.".into(),
        rules: Vec::new(),
        everything_else: State::Allow,
    };
    block_on(levels.save_level(&w.scope(), &mine)).unwrap();
    // The same engine (it reads the agents' files), with the store of levels.
    let placeholder = w.restarted();
    let engine = std::mem::replace(&mut w.engine, placeholder);
    w.engine = engine.with_levels(levels.clone());
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::new("mine").unwrap()),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();

    let (text, is_error) = ask_for_reviewer(&w, "t1");
    assert!(!is_error, "{text}");
    let prepared = for_reviewer(&w);
    assert_eq!(prepared.len(), 1);
    assert_eq!(prepared[0].approval_mode.as_str(), "mine");

    // Deleted behind the conversation's back: its turns still name it, and run as the default.
    assert!(block_on(levels.delete_level(&w.scope(), "mine")).unwrap());
    let (text, is_error) = ask_for_reviewer(&w, "t2");
    assert!(is_error, "{text}");
    assert!(text.contains("`mine` no longer exists"), "{text}");
    assert_eq!(
        for_reviewer(&w).len(),
        1,
        "no conversation on another level"
    );
}

#[test]
fn a_nested_run_keeps_its_callers_level_not_the_one_of_its_own_default() {
    // The caller asks before a call of an agent; the helper's default would never ask.
    let w = world_with_helper(true);
    let lenient = default(json!({ "approvalMode": "never" }));
    block_on(w.engine.set_agent_default(&w.slug, "helper", Some(lenient))).unwrap();
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("helper", "Get main.rs reviewed.", "nested"),
    );
    w.provider.push_tool_call(
        "n1",
        "papote__call_agent",
        call("reviewer", "Review main.rs.", "nested"),
    );
    let run = w.send("Get main.rs reviewed.");
    let first = w.pending_card();
    assert_eq!(first.turn_id, run, "the caller's call is asked about");

    let answer = CardAnswer::Confirmation {
        choice: ConfirmChoice::Confirm,
        reason: None,
        typed: None,
        pick: None,
        options: None,
    };
    let resumed = block_on(w.engine.answer_card(&first.id, &answer))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&resumed)).unwrap();

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let second = w.pending_card();
    assert_ne!(second.turn_id, run, "and so is the helper's own");
    assert_eq!(nested(&w).len(), 1, "the reviewer has not run");
}

#[test]
fn a_handoff_keeps_the_conversations_level_not_the_one_of_the_new_agents_default() {
    // The conversation never asks; the helper's default would ask before everything.
    let w = world_with_helper(false);
    let stricter = default(json!({ "effort": "low", "approvalMode": "ask-every" }));
    block_on(
        w.engine
            .set_agent_default(&w.slug, "helper", Some(stricter)),
    )
    .unwrap();
    w.provider.push_tool_call(
        "h1",
        "papote__call_agent",
        call("helper", "Take it from here.", "handoff"),
    );
    // Under the helper's default level this call would wait on the gate's card.
    w.provider.push_tool_call(
        "n1",
        "papote__call_agent",
        call("reviewer", "Review main.rs.", "nested"),
    );
    w.provider.push_text("Looks fine.");
    w.provider.push_text("Reviewed.");
    let run = w.send("Get main.rs reviewed.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed, "nothing asked");
    assert_eq!(result_of(&w, "n1").0, "Outcome: completed\n\nLooks fine.");
    let conv = w.conversation();
    assert_eq!(conv.approval_mode, ApprovalMode::Never);
    assert_eq!(
        (conv.agent.as_str(), conv.effort),
        ("helper", Some(Effort::Low)),
        "the effort of the helper's default"
    );
}
