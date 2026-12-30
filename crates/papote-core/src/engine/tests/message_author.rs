//! Each assistant message names the agent whose step wrote it ([`Message::agent`]), set when
//! it is created: a handoff, a change of agent between turns and a nested run leave the earlier
//! messages with their own author; any other role has none; and the model is never sent it.

use super::World;
use super::call_agent::{call, world_with_helper};
use super::outside::cc;
use super::outside_fake::Do;
use crate::choice::ChoicePatch;
use crate::fakes::block_on;
use crate::message::{Message, Role};

/// Each message's role and author, in order.
fn authors(messages: &[Message]) -> Vec<(Role, Option<&str>)> {
    messages
        .iter()
        .map(|m| (m.role, m.agent.as_deref()))
        .collect()
}

/// No request the model was sent carries an author.
fn never_sent(w: &World) {
    for request in w.provider.requests() {
        assert!(request.messages.iter().all(|m| m.agent.is_none()));
    }
}

#[test]
fn a_handoff_leaves_the_earlier_answer_with_the_agent_that_wrote_it() {
    let w = world_with_helper(false);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("reviewer", "Review main.rs.", "handoff"),
    );
    w.provider.push_text("Reviewing main.rs.");
    w.send("Get main.rs reviewed.");

    let messages = w.messages();
    assert_eq!(
        authors(&messages),
        vec![
            (Role::User, None),
            (Role::Assistant, Some("assistant")),
            (Role::Tool, None),
            (Role::Assistant, Some("reviewer")),
        ]
    );
    // Read back after a restart: the author is kept as created.
    let engine = w.restarted();
    let again = block_on(engine.conversation_snapshot(&w.conv))
        .unwrap()
        .messages;
    assert_eq!(again[&messages[1].id].agent.as_deref(), Some("assistant"));
    assert_eq!(again[&messages[3].id].agent.as_deref(), Some("reviewer"));
    never_sent(&w);
}

#[test]
fn a_change_of_agent_between_turns_keeps_each_turns_author() {
    let w = world_with_helper(false);
    w.provider.push_text("Hello from the Assistant.");
    w.send("Hi");
    let patch = ChoicePatch {
        agent: Some("reviewer".into()),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    w.provider.push_text("Hello from the reviewer.");
    w.send("Hi again");

    assert_eq!(
        authors(&w.messages()),
        vec![
            (Role::User, None),
            (Role::Assistant, Some("assistant")),
            (Role::User, None),
            (Role::Assistant, Some("reviewer")),
        ]
    );
    never_sent(&w);
}

#[test]
fn a_nested_runs_answer_is_the_called_agents() {
    let w = world_with_helper(false);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("reviewer", "Review main.rs.", "nested"),
    );
    w.provider.push_text("Looks fine.");
    w.provider.push_text("The reviewer says it looks fine.");
    w.send("Get main.rs reviewed.");

    let messages = w.messages();
    let nested = &super::call_agent::nested(&w)[0].id;
    let (inner, outer): (Vec<_>, Vec<_>) = messages.iter().partition(|m| &m.turn_id == nested);
    let inner: Vec<Message> = inner.into_iter().cloned().collect();
    let outer: Vec<Message> = outer.into_iter().cloned().collect();
    assert_eq!(
        authors(&inner),
        vec![(Role::User, None), (Role::Assistant, Some("reviewer"))]
    );
    assert_eq!(
        authors(&outer),
        vec![
            (Role::User, None),
            (Role::Assistant, Some("assistant")),
            (Role::Tool, None),
            (Role::Assistant, Some("assistant")),
        ]
    );
    never_sent(&w);
}

#[test]
fn an_outside_agents_answers_name_the_conversations_agent() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("First"),
        Do::EndStep,
        Do::Step,
        Do::Text("Second"),
        Do::EndStep,
        Do::Finish,
    ]);
    w.send("Go");
    let agent = w.conversation().agent;
    let answers: Vec<Option<String>> = w
        .messages()
        .into_iter()
        .filter(|m| m.role == Role::Assistant)
        .map(|m| m.agent)
        .collect();
    assert_eq!(answers, vec![Some(agent.clone()), Some(agent)]);
    assert!(
        w.messages()
            .iter()
            .filter(|m| m.role != Role::Assistant)
            .all(|m| m.agent.is_none())
    );
}
