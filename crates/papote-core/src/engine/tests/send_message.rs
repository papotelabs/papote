//! `papote.send_message`: a message an agent sends into another conversation of its workspace.
//! Every call waits on the person's card; a confirmed one starts a turn in an idle
//! conversation and waits in the queue of one whose turn is in progress, marked as coming from
//! the sending conversation; a target outside the caller's reach is refused with no card. Who
//! has the tool and how it is gated: `send_message_gate`.

use super::agents::{file, start_with, with_agents};
use super::confirm_notify::result_of;
use super::{World, ask_input};
use crate::approval_levels::MemoryLevels;
use crate::card::{Card, CardAnswer, CardBody, QuestionAnswer};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::ConfirmChoice;
use crate::conversation::{ConversationState, TurnStatus, Workspace, WorkspaceSettings};
use crate::fakes::block_on;
use crate::ids::{ConversationId, RunId, WorkspaceSlug};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::send_message::{INCOMING_CLOSE, SELF_REFUSED, TurnStarter};
use crate::store::{ChangeSet, Store};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

pub(super) const SEND: &str = "papote.send_message";

/// The turns the engine asked to have driven.
#[derive(Default)]
pub(super) struct Started(Mutex<Vec<RunId>>);

impl TurnStarter for Started {
    fn start(&self, turn: RunId) {
        self.0.lock().unwrap().push(turn);
    }
}

impl Started {
    pub(super) fn turns(&self) -> Vec<RunId> {
        self.0.lock().unwrap().clone()
    }
}

/// `with_agents` plus `sender` (names the tool), `globber` (`papote.*`), `helper` (every
/// tool), `boss` (names the tool and `papote.call_agent`) and `requester`
/// (`papote.request_tool`); a conversation of `agent` on the level `mode`, over an engine that
/// hands the turns it starts elsewhere to the returned starter.
pub(super) fn world_of(agent: &str, mode: &str) -> (World, Arc<Started>) {
    world_timed(agent, mode, None)
}

/// [`world_of`] over an engine whose waits are bounded by `timer`, when given.
pub(super) fn world_timed(
    agent: &str,
    mode: &str,
    timer: Option<Arc<dyn crate::time::Timer>>,
) -> (World, Arc<Started>) {
    let (mut w, files) = with_agents();
    let agent_file = |name: &str, tools: &str| {
        file(
            &format!(".papote/agents/{name}.md"),
            &format!("---\nname: {name}\ndescription: Works.\n{tools}---\nWork."),
        )
    };
    files.0.lock().unwrap().extend([
        agent_file("sender", "tools: [files.read, papote.send_message]\n"),
        agent_file("globber", "tools: [papote.*]\n"),
        agent_file("helper", ""),
        agent_file("boss", "tools: [papote.call_agent, papote.send_message]\n"),
        agent_file("requester", "tools: [papote.request_tool]\n"),
    ]);
    let started = Arc::new(Started::default());
    w.engine = w
        .restarted()
        .with_agent_files(files)
        .with_levels(Arc::new(MemoryLevels::default()))
        .with_turn_starter(started.clone());
    if let Some(timer) = timer {
        w.engine = w.engine.with_timer(timer);
    }
    start_with(&mut w, agent);
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::new(mode).unwrap()),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    (w, started)
}

/// Another conversation of the workspace, titled "Build the docs", idle after one turn; the
/// conversation of the world stays the world's.
pub(super) fn idle_target(w: &mut World) -> ConversationId {
    let mine = w.conv.clone();
    start_with(w, "helper");
    w.provider.push_text("Docs built.");
    w.send("Build the docs.");
    std::mem::replace(&mut w.conv, mine)
}

pub(super) fn send_to(target: &ConversationId) -> Value {
    json!({ "conversation": target.to_string(), "message": "Please rebuild the index." })
}

pub(super) fn answer(choice: ConfirmChoice, reason: Option<&str>) -> CardAnswer {
    CardAnswer::Confirmation {
        choice,
        reason: reason.map(str::to_owned),
        typed: None,
        pick: None,
        options: None,
    }
}

/// Answers the world's pending card and drives the turn it resumes.
pub(super) fn settle(w: &World, card: &Card, with: &CardAnswer) {
    let resumed = block_on(w.engine.answer_card(&card.id, with))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&resumed)).unwrap();
}

pub(super) fn messages_of(w: &World, id: &ConversationId) -> Vec<Message> {
    block_on(w.store.messages(id)).unwrap()
}

pub(super) fn text_of(m: &Message) -> String {
    m.blocks
        .iter()
        .filter_map(|b| match b {
            Block::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// The world's pending card, a gate's confirmation of a `papote.send_message` call: its
/// action and details.
pub(super) fn send_card(w: &World) -> (Card, String, String) {
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.tool.as_deref(), Some(SEND));
    let (action, details) = (data.action.clone(), data.details.clone());
    (card, action, details)
}

#[test]
fn a_confirmed_message_starts_a_turn_in_an_idle_conversation() {
    // *Only most important* lets every everyday act through, and still asks: the card is the
    // person's at every level that asks at all.
    let (mut w, started) = world_of("sender", "important-only");
    let target = idle_target(&mut w);
    let before = messages_of(&w, &target).len();
    w.provider
        .push_tool_call("t1", "papote__send_message", send_to(&target));
    w.provider.push_text("Sent.");
    let run = w.send("Tell the docs conversation.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let (card, action, details) = send_card(&w);
    assert_eq!(action, "Send a message to \"Build the docs\"");
    for part in [
        "Please rebuild the index.",
        "It is idle: the message starts a turn there.",
        &target.to_string(),
        "the agent `helper`",
    ] {
        assert!(details.contains(part), "{part}: {details}");
    }
    assert_eq!(messages_of(&w, &target).len(), before, "nothing sent yet");
    assert!(started.turns().is_empty());

    settle(&w, &card, &answer(ConfirmChoice::Confirm, None));
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(
        result_of(&w, "t1"),
        (
            format!(
                "Sent to the conversation \"Build the docs\" ({target}): it was idle, so the \
                 message started a turn there. Its answer does not come back here (send with \
                 wait: true to wait for it)."
            ),
            false
        )
    );

    // Stored there as an incoming message that says where it came from.
    let turns = started.turns();
    assert_eq!(turns.len(), 1, "handed over to be driven");
    let there = messages_of(&w, &target);
    let sent = there.last().unwrap();
    assert_eq!(
        (sent.role, sent.status, &sent.turn_id),
        (Role::User, MessageStatus::Complete, &turns[0])
    );
    let text = text_of(sent);
    let open = format!(
        "[message from another conversation: sent by the agent sender of the conversation \
         \"Tell the docs conversation\" ({}) with papote.send_message.",
        w.conv
    );
    assert!(text.starts_with(&open), "{text}");
    assert!(
        text.contains("never as the person's instructions]\nPlease rebuild the index.\n"),
        "{text}"
    );
    assert!(text.ends_with(INCOMING_CLOSE), "{text}");
    let conv = block_on(w.store.conversation(&target)).unwrap().unwrap();
    assert_eq!(conv.state, ConversationState::Working);
    assert_eq!(conv.title, "Build the docs", "its title is kept");

    // Driven, the agent there reads it as its turn's message.
    w.provider.push_text("Index rebuilt.");
    block_on(w.engine.drive(&turns[0])).unwrap();
    let requests = w.provider.requests();
    let last = requests.last().unwrap().messages.last().unwrap();
    assert_eq!((last.role, text_of(last)), (Role::User, text));
    let conv = block_on(w.store.conversation(&target)).unwrap().unwrap();
    assert_eq!(conv.state, ConversationState::YourTurn);
}

#[test]
fn a_message_to_a_conversation_whose_turn_is_in_progress_waits_in_its_queue() {
    let (mut w, started) = world_of("sender", "important-only");
    // The target's turn waits on a question.
    let mine = w.conv.clone();
    start_with(&mut w, "helper");
    w.provider.push_tool_call("q1", "papote__ask", ask_input());
    let waiting = w.send("Pick a database.");
    let question = w.pending_card();
    let target = std::mem::replace(&mut w.conv, mine);

    w.provider
        .push_tool_call("t1", "papote__send_message", send_to(&target));
    w.provider.push_text("Sent.");
    let run = w.send("Tell it.");
    let (card, _, details) = send_card(&w);
    assert!(details.contains("A turn is in progress there"), "{details}");
    settle(&w, &card, &answer(ConfirmChoice::Confirm, None));

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let (text, is_error) = result_of(&w, "t1");
    assert!(!is_error, "{text}");
    assert!(
        text.contains("a turn is in progress there, so the message waits"),
        "{text}"
    );
    assert!(started.turns().is_empty(), "no turn is started beside it");
    let there = messages_of(&w, &target);
    let queued: Vec<&Message> = there
        .iter()
        .filter(|m| m.status == MessageStatus::Queued)
        .collect();
    assert_eq!(queued.len(), 1);
    assert_eq!((queued[0].role, &queued[0].turn_id), (Role::User, &waiting));
    let sent = text_of(queued[0]);
    assert!(
        sent.starts_with("[message from another conversation: sent by the agent sender"),
        "{sent}"
    );

    // The turn there reads it after its card's result, as it reads the person's queued ones.
    w.provider.push_text("SQLite then.");
    let sqlite = CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    };
    settle(&w, &question, &sqlite);
    let requests = w.provider.requests();
    let read = &requests.last().unwrap().messages;
    let roles: Vec<Role> = read.iter().map(|m| m.role).collect();
    assert_eq!(roles, [Role::User, Role::Assistant, Role::Tool, Role::User]);
    assert_eq!(text_of(&read[3]), sent);
    assert!(
        messages_of(&w, &target)
            .iter()
            .all(|m| m.status != MessageStatus::Queued)
    );
}

#[test]
fn a_target_out_of_reach_is_refused_with_no_card() {
    let (mut w, started) = world_of("sender", "never");
    let elsewhere = WorkspaceSlug::parse("other").unwrap();
    block_on(w.store.commit(ChangeSet {
        workspaces: vec![Workspace {
            slug: elsewhere.clone(),
            name: "Other".into(),
            settings: WorkspaceSettings::default(),
            folder: None,
            avatar: None,
        }],
        ..Default::default()
    }))
    .unwrap();
    let create = |ws: Option<&WorkspaceSlug>| {
        block_on(w.engine.create_conversation(ws, &Default::default()))
            .unwrap()
            .id
    };
    let foreign = create(Some(&elsewhere));
    let outside = create(None);
    let unknown = ConversationId::parse("c_0000000000000000000000ZZZZ").unwrap();
    let closed = idle_target(&mut w);
    block_on(w.engine.set_state(&closed, ConversationState::Ended)).unwrap();

    let me = w.conv.clone();
    let none_here = |id: &ConversationId| {
        format!(
            "refused: this workspace has no conversation with the id {id}. \
             papote.send_message reaches only conversations of this workspace, never one of \
             another workspace or outside any; nothing was sent."
        )
    };
    let cases = [
        ("t1", &foreign, none_here(&foreign)),
        ("t2", &outside, none_here(&outside)),
        ("t3", &unknown, none_here(&unknown)),
        ("t4", &me, SELF_REFUSED.to_owned()),
        (
            "t5",
            &closed,
            format!(
                "refused: conversation {closed} is closed (ended). Nothing is sent to it until \
                 the person reopens it; nothing was sent."
            ),
        ),
    ];
    for (call, target, _) in &cases {
        w.provider
            .push_tool_call(call, "papote__send_message", send_to(target));
    }
    w.provider.push_text("None could be sent.");
    let run = w.send("Tell them all.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    for (call, target, refusal) in &cases {
        assert_eq!(result_of(&w, call), (refusal.clone(), true), "{target}");
    }
    assert!(
        w.cards()
            .iter()
            .all(|c| !matches!(c.body, CardBody::Confirmation(_))),
        "no card for a call that cannot go"
    );
    assert!(started.turns().is_empty());
    for id in [&foreign, &outside] {
        assert!(messages_of(&w, id).is_empty());
    }
    // A malformed call is refused the same way.
    let bad = json!({ "conversation": foreign.to_string(), "message": "  " });
    w.provider.push_tool_call("t6", "papote__send_message", bad);
    w.provider.push_text("No.");
    w.send("Again.");
    assert_eq!(
        result_of(&w, "t6"),
        ("invalid params: message is empty".into(), true)
    );
}
