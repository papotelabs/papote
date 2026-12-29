//! `papote.call_agent`: a nested run answers its call (and waits on a card with its caller), a
//! handoff gives the conversation another agent in the same turn, `new` prepares a
//! conversation unsent; the gate's card, the refusals, Stop and the depth limit.

use super::World;
use super::agents::{file, start_with, with_agents};
use super::ask_input;
use super::confirm_notify::result_of;
use crate::card::{CardAnswer, CardBody, CardStatus, QuestionAnswer};
use crate::choice::{ApprovalMode, ChoicePatch, Effort};
use crate::confirm::{ConfirmChoice, ConfirmSource};
use crate::conversation::{ConversationState, Turn, TurnStatus};
use crate::fakes::block_on;
use crate::history::STOPPED;
use crate::notify::NotifyAction;
use crate::store::Store;
use crate::tools::dotted_name;
use serde_json::{Value, json};

pub(super) fn call(agent: &str, task: &str, mode: &str) -> Value {
    json!({ "agent": agent, "task": task, "mode": mode })
}

/// `with_agents` plus `helper`, an agent with every tool, and a conversation of the Assistant
/// (`asks`: in the default approval mode, else set to never ask).
pub(super) fn world_with_helper(asks: bool) -> World {
    let (mut w, files) = with_agents();
    files.0.lock().unwrap().push(file(
        ".papote/agents/helper.md",
        "---\nname: helper\ndescription: Helps.\n---\nHelp the agent that calls you.",
    ));
    start_with(&mut w, "assistant");
    if !asks {
        let patch = ChoicePatch {
            approval_mode: Some(ApprovalMode::Never),
            ..Default::default()
        };
        block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    }
    w
}

fn turns(w: &World) -> Vec<Turn> {
    block_on(w.store.turns(&w.conv)).unwrap()
}

pub(super) fn nested(w: &World) -> Vec<Turn> {
    turns(w).into_iter().filter(Turn::is_nested).collect()
}

fn sqlite() -> CardAnswer {
    CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    }
}

#[test]
fn a_nested_run_sees_only_its_task_and_its_last_message_answers_the_call() {
    let w = world_with_helper(false);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("reviewer", "Review main.rs.", "nested"),
    );
    w.provider.push_text("Looks fine.");
    w.provider.push_text("The reviewer says it looks fine.");
    let run = w.send("Get main.rs reviewed.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(
        result_of(&w, "t1"),
        ("Outcome: completed\n\nLooks fine.".into(), false)
    );
    let inner = nested(&w);
    assert_eq!(inner.len(), 1);
    let parent = inner[0].parent.as_ref().unwrap();
    assert_eq!((&parent.turn, parent.agent.as_str()), (&run, "reviewer"));
    assert_eq!(parent.tool_call.0, "t1");
    assert_eq!(inner[0].status, TurnStatus::Completed);

    let requests = w.provider.requests();
    assert_eq!(requests.len(), 3);
    // The reviewer's step: its instructions, the task alone, its own tools.
    let own = &requests[1];
    assert!(
        own.system
            .ends_with("## Your own instructions\nReview the code the person points at."),
        "{}",
        own.system
    );
    assert_eq!(own.messages.len(), 1);
    assert!(
        serde_json::to_string(&own.messages[0])
            .unwrap()
            .contains("Review main.rs.")
    );
    let offered: Vec<String> = own.tools.iter().map(|t| dotted_name(&t.name)).collect();
    assert!(
        !offered.contains(&"papote.call_agent".to_owned()),
        "{offered:?}"
    );
    // The caller's next step: its own thread, the nested messages left out.
    assert_eq!(requests[2].messages.len(), 3);
    let conv = w.conversation();
    assert_eq!(conv.state, ConversationState::YourTurn);
    assert_eq!(conv.agent, "assistant");
}

#[test]
fn a_card_in_a_nested_run_holds_its_caller_and_the_answer_resumes_both() {
    let w = world_with_helper(false);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("helper", "Pick a database.", "nested"),
    );
    w.provider.push_tool_call("a1", "papote__ask", ask_input());
    w.provider.push_text("SQLite it is.");
    w.provider.push_text("The helper chose SQLite.");
    let run = w.send("Choose a database.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(w.conversation().state, ConversationState::NeedsYou);
    let card = w.pending_card();
    assert_ne!(card.turn_id, run, "the card is the nested run's");
    assert_eq!(w.turn(&card.turn_id).status, TurnStatus::Waiting);

    let resumed = block_on(w.engine.answer_card(&card.id, &sqlite()))
        .unwrap()
        .unwrap();
    assert_eq!(resumed, run, "the top turn is the one driven");
    block_on(w.engine.drive(&resumed)).unwrap();

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.turn(&card.turn_id).status, TurnStatus::Completed);
    assert_eq!(result_of(&w, "t1").0, "Outcome: completed\n\nSQLite it is.");
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
}

#[test]
fn a_handoff_goes_on_in_the_same_turn_with_the_new_agent() {
    let w = world_with_helper(false);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("reviewer", "Review main.rs.", "handoff"),
    );
    w.provider.push_text("Reviewing main.rs.");
    let run = w.send("Get main.rs reviewed.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let conv = w.conversation();
    assert_eq!(conv.agent, "reviewer");
    assert_eq!(
        conv.effort,
        Some(Effort::High),
        "the reviewer file's effort"
    );
    let (text, is_error) = result_of(&w, "t1");
    assert!(!is_error);
    assert!(text.contains("You are now reviewer"), "{text}");
    assert!(text.ends_with("Review main.rs."), "{text}");
    let requests = w.provider.requests();
    assert_eq!(requests.len(), 2);
    assert!(
        requests[1]
            .system
            .ends_with("Review the code the person points at."),
        "{}",
        requests[1].system
    );
    assert_eq!(requests[1].messages.len(), 3, "it sees the whole thread");
    assert!(nested(&w).is_empty());
}

#[test]
fn new_prepares_a_conversation_unsent_and_runs_nothing() {
    let w = world_with_helper(false);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("reviewer", "Review main.rs before Friday.", "new"),
    );
    w.provider.push_text("Prepared.");
    w.send("Have someone review main.rs.");

    let (text, is_error) = result_of(&w, "t1");
    assert!(!is_error, "{text}");
    assert!(text.contains("/w/dev?c="), "{text}");
    let prepared = block_on(w.store.conversations(&w.slug))
        .unwrap()
        .into_iter()
        .find(|c| c.id != w.conv && c.agent == "reviewer")
        .expect("a conversation with the reviewer");
    assert_eq!(
        prepared.next_message.as_deref(),
        Some("Review main.rs before Friday.")
    );
    assert!(
        prepared.title.starts_with("Review main.rs"),
        "{}",
        prepared.title
    );
    assert_eq!(prepared.message_count, 0);
    assert_eq!(prepared.state, ConversationState::YourTurn);
    assert_eq!(w.provider.requests().len(), 2, "nothing ran");

    let cards = w.cards();
    assert_eq!(cards.len(), 1, "{cards:?}");
    assert_eq!(cards[0].status, None);
    let CardBody::Notification(data) = &cards[0].body else {
        panic!("not a notification: {:?}", cards[0]);
    };
    let Some(NotifyAction::Link { link, .. }) = &data.action else {
        panic!("no link action: {data:?}");
    };
    assert_eq!(link, &format!("/w/{}?c={}", w.slug, prepared.id));
}

#[test]
fn a_conversation_that_asks_shows_the_gate_card_first() {
    let w = world_with_helper(true);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("reviewer", "Review main.rs.", "nested"),
    );
    w.provider.push_text("Fine.");
    w.provider.push_text("Done.");
    let run = w.send("Get main.rs reviewed.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(nested(&w).is_empty(), "nothing runs before the answer");
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.tool.as_deref(), Some("papote.call_agent"));
    // The person reads the agent's label; its name once, in code.
    assert_eq!(data.action, "Run Reviewer on a task");
    assert!(
        data.details
            .starts_with("**Reviewer** (` reviewer `) runs inside this conversation")
            && data.details.contains("> Review main.rs."),
        "{}",
        data.details
    );

    let answer = CardAnswer::Confirmation {
        choice: ConfirmChoice::Confirm,
        reason: None,
        typed: None,
        pick: None,
        options: None,
    };
    let resumed = block_on(w.engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&resumed)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(result_of(&w, "t1").0, "Outcome: completed\n\nFine.");
}

#[test]
fn an_unknown_agent_and_a_handoff_to_oneself_are_refused() {
    let w = world_with_helper(false);
    w.provider
        .push_tool_call("t1", "papote__call_agent", call("nobody", "x", "nested"));
    w.provider.push_tool_call(
        "t2",
        "papote__call_agent",
        call("assistant", "x", "handoff"),
    );
    w.provider.push_text("Ok.");
    w.send("Try.");
    let (t1, e1) = result_of(&w, "t1");
    assert!(e1 && t1.contains("unknown agent: nobody"), "{t1}");
    let (t2, e2) = result_of(&w, "t2");
    assert!(e2 && t2.contains("already assistant"), "{t2}");
    assert!(nested(&w).is_empty());
}

#[test]
fn a_called_agent_cannot_hand_off_nor_close_the_conversation() {
    let w = world_with_helper(false);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("helper", "Do it.", "nested"),
    );
    w.provider
        .push_tool_call("h1", "papote__call_agent", call("reviewer", "x", "handoff"));
    w.provider.push_tool_call("c1", "papote__close", json!({}));
    w.provider.push_text("Could not.");
    w.provider.push_text("Ok.");
    let run = w.send("Go.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let (h1, e1) = result_of(&w, "h1");
    assert!(e1 && h1.contains("cannot hand off"), "{h1}");
    let (c1, e2) = result_of(&w, "c1");
    assert!(e2 && c1.contains("cannot close"), "{c1}");
    let conv = w.conversation();
    assert_eq!(conv.state, ConversationState::YourTurn, "not ended");
    assert_eq!(conv.agent, "assistant");
}

#[test]
fn stop_while_a_nested_run_waits_ends_it_with_its_caller() {
    let w = world_with_helper(false);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("helper", "Pick a database.", "nested"),
    );
    w.provider.push_tool_call("a1", "papote__ask", ask_input());
    let run = w.send("Choose a database.");
    let card = w.pending_card();

    let stopped = block_on(w.engine.stop(&w.conv)).unwrap();
    assert_eq!(
        stopped,
        Some(run.clone()),
        "the top turn is the one stopped"
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    assert_eq!(w.turn(&card.turn_id).status, TurnStatus::Stopped);
    let card = w.cards().into_iter().find(|c| c.id == card.id).unwrap();
    assert_eq!(card.status, Some(CardStatus::Expired));
    assert_eq!(result_of(&w, "a1"), (STOPPED.into(), true));
    assert_eq!(result_of(&w, "t1"), (STOPPED.into(), true));
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
}

#[test]
fn calls_nest_three_deep_and_no_deeper() {
    let w = world_with_helper(false);
    let deeper = |id: &str| {
        w.provider
            .push_tool_call(id, "papote__call_agent", call("helper", "Go on.", "nested"));
    };
    deeper("t1");
    deeper("n1");
    deeper("n2");
    deeper("n3");
    w.provider.push_text("three");
    w.provider.push_text("two");
    w.provider.push_text("one");
    w.provider.push_text("zero");
    let run = w.send("Go deep.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let (n3, refused) = result_of(&w, "n3");
    assert!(refused && n3.contains("too deep"), "{n3}");
    assert_eq!(result_of(&w, "n2").0, "Outcome: completed\n\nthree");
    assert_eq!(result_of(&w, "t1").0, "Outcome: completed\n\none");
    assert_eq!(nested(&w).len(), 3);
}

#[test]
fn a_reused_call_id_does_not_take_up_another_agents_run_unasked() {
    let w = world_with_helper(true);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("helper", "Pick a database.", "nested"),
    );
    w.provider.push_text("SQLite.");
    // The provider reuses the id for a call of another agent in the same turn.
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("assistant", "Delete everything.", "nested"),
    );
    w.provider.push_text("Done.");
    w.send("Choose a database.");
    let card = w.pending_card();
    let answer = CardAnswer::Confirmation {
        choice: ConfirmChoice::Confirm,
        reason: None,
        typed: None,
        pick: None,
        options: None,
    };
    let run = block_on(w.engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    assert_eq!(nested(&w).len(), 1, "the second call started no run");
    let second = w
        .messages()
        .iter()
        .filter(|m| m.role == crate::message::Role::Tool)
        .flat_map(|m| m.blocks.iter())
        .filter_map(|b| match b {
            crate::message::Block::ToolResult {
                tool_call_id,
                content,
                is_error,
                ..
            } if tool_call_id.0 == "t1" => Some((content.clone(), *is_error)),
            _ => None,
        })
        .nth(1)
        .expect("a result for the second call");
    assert!(second.1, "{second:?}");
    assert!(second.0.contains("already used"), "{second:?}");
}
