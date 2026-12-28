//! `papote.call_agent` in mode `start`: a conversation that runs at once on the caller's level,
//! judged as `agent.call:start:<agent>`; one budget pool for the caller's turn and what it
//! started; the tools that control a started conversation with no card, and only that one;
//! the depth limit; the parent on the wire.

use super::agents::{file, start_with, with_agents};
use super::call_agent::call;
use super::confirm_notify::result_of;
use super::send_message::{answer, idle_target, messages_of, settle, text_of};
use super::{World, dev_scope};
use crate::approval_levels::{LevelStore, MemoryLevels};
use crate::card::{CardBody, CardStatus};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::ConfirmChoice;
use crate::conversation::{Conversation, ConversationState, PreparedBy, TurnStatus};
use crate::fakes::{Script, block_on};
use crate::ids::{ConversationId, RunId};
use crate::permission_items::{ApprovalLevel, Item, Rule, SizeCondition, State};
use crate::provider::{ProviderEvent, Usage};
use crate::send_message::{Sleep, TurnStarter};
use crate::store::{ChangeSet, Store};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// The turns the engine asked to have driven; `timeout_now`: its timer is already up;
/// `nap_timer`: its timer is up once three naps (a 250 ms sleep) were asked, the naps being
/// over at once.
#[derive(Default)]
pub(super) struct Starter {
    turns: Mutex<Vec<RunId>>,
    pub(super) timeout_now: bool,
    pub(super) nap_timer: bool,
    naps: Arc<AtomicUsize>,
}

impl TurnStarter for Starter {
    fn start(&self, turn: RunId) {
        self.turns.lock().unwrap().push(turn);
    }

    fn sleep(&self, ms: u64) -> Option<Sleep> {
        if self.nap_timer {
            if ms == 250 {
                self.naps.fetch_add(1, Ordering::SeqCst);
                return Some(Box::pin(std::future::ready(())));
            }
            let naps = self.naps.clone();
            let mut polls = 0_u32;
            // A bound on the polls: a wait that never naps fails the test, not hangs it.
            return Some(Box::pin(std::future::poll_fn(move |cx| {
                polls += 1;
                if naps.load(Ordering::SeqCst) >= 3 || polls > 100_000 {
                    return std::task::Poll::Ready(());
                }
                cx.waker().wake_by_ref();
                std::task::Poll::Pending
            })));
        }
        self.timeout_now
            .then(|| Box::pin(std::future::ready(())) as Sleep)
    }
}

impl Starter {
    /// A starter whose timer is up once three naps were asked, the naps being over at once.
    pub(super) fn napping() -> Self {
        Self {
            nap_timer: true,
            ..Default::default()
        }
    }

    /// How many naps (250 ms sleeps) were asked of it.
    pub(super) fn naps(&self) -> usize {
        self.naps.load(Ordering::SeqCst)
    }

    pub(super) fn turns(&self) -> Vec<RunId> {
        self.turns.lock().unwrap().clone()
    }
}

/// A conversation of `agent` (`boss` names `papote.call_agent` and `papote.send_message`, the
/// Assistant has every tool, `helper` too) on the level `mode`, beside a `helper`, over an
/// engine that hands the turns it starts to the returned starter.
pub(super) fn world_of(
    agent: &str,
    mode: &str,
    levels: Arc<MemoryLevels>,
    timeout_now: bool,
) -> (World, Arc<Starter>) {
    let starter = Starter {
        timeout_now,
        ..Default::default()
    };
    world_with(agent, mode, levels, starter)
}

/// [`world_of`] over a starter made by the test.
pub(super) fn world_with(
    agent: &str,
    mode: &str,
    levels: Arc<MemoryLevels>,
    starter: Starter,
) -> (World, Arc<Starter>) {
    let (mut w, files) = with_agents();
    files.0.lock().unwrap().extend([
        file(
            ".papote/agents/helper.md",
            "---\nname: helper\ndescription: Helps.\n---\nHelp.",
        ),
        file(
            ".papote/agents/boss.md",
            "---\nname: boss\ndescription: Leads.\ntools: [papote.call_agent, papote.send_message]\n---\nLead.",
        ),
    ]);
    let starter = Arc::new(starter);
    w.engine = w
        .restarted()
        .with_agent_files(files)
        .with_levels(levels)
        .with_turn_starter(starter.clone());
    start_with(&mut w, agent);
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::new(mode).unwrap()),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    (w, starter)
}

pub(super) fn world(agent: &str, mode: &str) -> (World, Arc<Starter>) {
    world_of(agent, mode, Arc::new(MemoryLevels::default()), false)
}

pub(super) fn conv_of(w: &World, id: &ConversationId) -> Conversation {
    block_on(w.store.conversation(id)).unwrap().unwrap()
}

/// The conversations the world's agent started.
pub(super) fn started(w: &World) -> Vec<Conversation> {
    block_on(w.store.conversations(&w.slug))
        .unwrap()
        .into_iter()
        .filter(|c| c.prepared_by.as_ref().is_some_and(|by| by.started))
        .collect()
}

pub(super) fn start_call(w: &World, id: &str, task: &str) {
    w.provider
        .push_tool_call(id, "papote__call_agent", call("helper", task, "start"));
}

/// A tool call that costs 100 micros (100 input tokens at $1 per million).
pub(super) fn costing(id: &str, name: &str, input: Value) -> Script {
    Script::Stream(vec![
        Ok(ProviderEvent::ToolCall {
            id: id.into(),
            name: name.into(),
            input,
        }),
        Ok(ProviderEvent::Usage(Usage {
            input_tokens: 100,
            ..Default::default()
        })),
        Ok(ProviderEvent::Finished("tool_use".into())),
    ])
}

pub(super) fn pending_of(w: &World, conv: &ConversationId) -> Vec<crate::card::Card> {
    block_on(w.store.cards(conv))
        .unwrap()
        .into_iter()
        .filter(|c| c.status == Some(CardStatus::Pending))
        .collect()
}

/// The caller starts a helper and the world drives its turn to its end ("Docs built."): the
/// caller's first turn and the started conversation.
pub(super) fn started_and_done(w: &World, starter: &Starter) -> (RunId, ConversationId) {
    start_call(w, "t1", "Build the docs.");
    w.provider.push_text("Started it.");
    let run = w.send("Get the docs built in the background.");
    let child = started(w).pop().expect("a started conversation").id;
    w.provider.push_text("Docs built.");
    block_on(w.engine.drive(&starter.turns()[0])).unwrap();
    (run, child)
}

#[test]
fn start_runs_at_once_with_no_card_where_the_level_allows() {
    let (w, starter) = world("assistant", "never");
    start_call(&w, "t1", "Build the docs.");
    w.provider.push_text("Started it.");
    let run = w.send("Get the docs built in the background.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed, "no card");
    let (text, is_error) = result_of(&w, "t1");
    assert!(!is_error, "{text}");
    assert!(
        text.starts_with("Started a conversation with helper"),
        "{text}"
    );
    let child = started(&w).pop().expect("a started conversation");
    assert!(text.contains(child.id.as_str()), "{text}");
    assert_eq!(child.agent, "helper");
    assert_eq!(child.approval_mode, ApprovalMode::Never, "the caller's");
    assert_eq!(child.state, ConversationState::Working);
    assert_eq!(child.next_message, None, "the task is sent, not waiting");
    assert_eq!(child.title, "Build the docs");
    // The parent on the wire, for the tree of conversations.
    assert_eq!(
        serde_json::to_value(&child).unwrap()["preparedBy"],
        json!({ "conversation": w.conv, "agent": "assistant", "sharedFolder": false, "started": true })
    );

    // Its turn runs in the background: saved running, handed to the server to drive.
    let turns = starter.turns();
    assert_eq!(turns.len(), 1);
    let turn = w.turn(&turns[0]);
    assert_eq!(
        (turn.status, turn.pool.clone()),
        (TurnStatus::Running, Some(run))
    );
    let sent = messages_of(&w, &child.id);
    assert_eq!(text_of(&sent[0]), "Build the docs.");

    w.provider.push_text("Docs built.");
    block_on(w.engine.drive(&turns[0])).unwrap();
    assert_eq!(conv_of(&w, &child.id).state, ConversationState::YourTurn);
}

#[test]
fn start_asks_at_a_level_that_asks_and_nothing_starts_before_the_answer() {
    let (w, starter) = world("assistant", "ask-large");
    start_call(&w, "t1", "Build the docs.");
    let run = w.send("Get the docs built in the background.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.tool.as_deref(), Some("papote.call_agent"));
    // The person reads the card: the agent by its label, then its name once.
    assert_eq!(data.action, "Start a conversation with Helper");
    assert!(
        data.details
            .starts_with("A new conversation with **Helper** (` helper `) starts"),
        "{}",
        data.details
    );
    assert!(started(&w).is_empty() && starter.turns().is_empty());

    w.provider.push_text("Started it.");
    settle(&w, &card, &answer(ConfirmChoice::Confirm, None));
    let child = started(&w).pop().expect("started once confirmed");
    assert_eq!(child.approval_mode, ApprovalMode::AskLarge, "the caller's");
    assert_eq!(starter.turns().len(), 1);
}

#[test]
fn start_is_refused_where_the_level_denies_it_and_the_started_one_gets_a_persons_level() {
    let levels = Arc::new(MemoryLevels::default());
    let level = |id: &str, rules: Vec<Rule>| ApprovalLevel {
        id: id.into(),
        name: id.into(),
        description: "For tests.".into(),
        rules,
        everything_else: State::Allow,
    };
    let no_start = Rule {
        item: Item::parse("agent.call:start:*").unwrap(),
        size: SizeCondition::Any,
        state: State::Deny,
        once_a_turn: false,
    };
    block_on(levels.save_level(&dev_scope(), &level("no-start", vec![no_start]))).unwrap();
    block_on(levels.save_level(&dev_scope(), &level("mine", Vec::new()))).unwrap();

    let (w, starter) = world_of("assistant", "no-start", levels.clone(), false);
    start_call(&w, "t1", "Build the docs.");
    w.provider.push_text("Refused.");
    w.send("Get the docs built in the background.");
    let (text, is_error) = result_of(&w, "t1");
    assert!(
        is_error && text.contains("refused by the agent's approval level"),
        "{text}"
    );
    assert!(started(&w).is_empty() && starter.turns().is_empty());
    assert!(pending_of(&w, &w.conv).is_empty(), "refused with no card");

    let (w, _) = world_of("assistant", "mine", levels, false);
    start_call(&w, "t1", "Build the docs.");
    w.provider.push_text("Started it.");
    w.send("Get the docs built in the background.");
    let child = started(&w).pop().expect("started");
    assert_eq!(
        child.approval_mode.as_str(),
        "mine",
        "never stricter nor more lenient"
    );
}

#[test]
fn the_tools_that_control_a_started_conversation_work_on_it_and_refuse_any_other() {
    let (mut w, starter) = world("assistant", "never");
    let (_, child) = started_and_done(&w, &starter);
    let other = idle_target(&mut w);
    let id = |c: &ConversationId| json!({ "conversation": c.to_string() });
    let calls = [
        ("w1", "papote__wait_conversation", id(&child)),
        ("r1", "papote__read_conversation", id(&child)),
        (
            "l1",
            "papote__list_conversations",
            json!({ "startedByThis": true }),
        ),
        ("w2", "papote__wait_conversation", id(&other)),
        ("r2", "papote__read_conversation", id(&other)),
        ("x2", "papote__stop_conversation", id(&other)),
        ("c2", "papote__close_conversation", id(&other)),
        ("c1", "papote__close_conversation", id(&child)),
    ];
    for (call_id, name, input) in calls {
        w.provider.push_tool_call(call_id, name, input);
    }
    w.provider.push_text("Checked.");
    w.send("Check on the docs.");

    let (text, is_error) = result_of(&w, "w1");
    assert!(!is_error, "{text}");
    assert!(
        text.contains("is your-turn") && text.ends_with("Docs built."),
        "{text}"
    );
    let (text, is_error) = result_of(&w, "r1");
    assert!(!is_error && text.contains("Build the docs."), "{text}");
    let (text, is_error) = result_of(&w, "l1");
    let listed: Value = serde_json::from_str(&text).unwrap();
    assert!(!is_error && listed["total"] == 1, "{text}");
    assert_eq!(listed["conversations"][0]["id"], child.to_string());
    assert_eq!(listed["conversations"][0]["startedBy"], w.conv.to_string());
    for refused in ["w2", "x2", "c2"] {
        let (text, is_error) = result_of(&w, refused);
        assert!(
            is_error && text.contains("you did not start"),
            "{refused}: {text}"
        );
    }
    let (text, is_error) = result_of(&w, "r2");
    assert!(
        is_error && text.starts_with("papote.read_conversation exists but is not available"),
        "{text}"
    );
    let (text, is_error) = result_of(&w, "c1");
    assert!(
        !is_error && text.starts_with("Closed the conversation"),
        "{text}"
    );
    assert_eq!(conv_of(&w, &child).state, ConversationState::Ended);
    assert_eq!(conv_of(&w, &other).state, ConversationState::YourTurn);
}

#[test]
fn a_wait_times_out_a_stop_ends_the_turn_and_a_close_needs_the_turn_over() {
    let levels = Arc::new(MemoryLevels::default());
    let (w, starter) = world_of("assistant", "never", levels, true);
    start_call(&w, "t1", "Build the docs.");
    w.provider.push_text("Started it.");
    w.send("Get the docs built in the background.");
    let child = started(&w).pop().unwrap().id;
    let id = json!({ "conversation": child.to_string(), "timeoutSeconds": 1 });
    let plain = json!({ "conversation": child.to_string() });

    // Never driven here: still working when the timer is up.
    w.provider
        .push_tool_call("w1", "papote__wait_conversation", id);
    w.provider
        .push_tool_call("c1", "papote__close_conversation", plain.clone());
    w.provider
        .push_tool_call("x1", "papote__stop_conversation", plain.clone());
    w.provider
        .push_tool_call("c2", "papote__close_conversation", plain);
    w.provider.push_text("Done.");
    w.send("Wait for it, then stop it.");

    let (text, is_error) = result_of(&w, "w1");
    assert!(
        !is_error && text.starts_with("Timed out") && text.contains("still working"),
        "{text}"
    );
    let (text, is_error) = result_of(&w, "c1");
    assert!(is_error && text.contains("turn in progress"), "{text}");
    let (text, is_error) = result_of(&w, "x1");
    assert!(!is_error && text.starts_with("Stopped the turn"), "{text}");
    assert_eq!(w.turn(&starter.turns()[0]).status, TurnStatus::Stopped);
    let (text, is_error) = result_of(&w, "c2");
    assert!(
        !is_error && text.starts_with("Closed the conversation"),
        "{text}"
    );
    assert_eq!(conv_of(&w, &child).state, ConversationState::Ended);
}

#[test]
fn a_conversation_only_prepared_is_not_the_callers_to_control() {
    let (w, _) = world("assistant", "never");
    w.provider.push_tool_call(
        "n1",
        "papote__call_agent",
        call("helper", "Draft the docs.", "new"),
    );
    w.provider.push_text("Prepared it.");
    w.send("Prepare the docs.");
    let prepared = block_on(w.store.conversations(&w.slug))
        .unwrap()
        .into_iter()
        .find(|c| c.prepared_by.is_some())
        .expect("a prepared conversation");
    assert!(prepared.prepared_by.as_ref().is_some_and(|by| !by.started));

    w.provider.push_tool_call(
        "w1",
        "papote__wait_conversation",
        json!({ "conversation": prepared.id.to_string() }),
    );
    w.provider.push_text("Waited.");
    w.send("Wait for it.");
    let (text, is_error) = result_of(&w, "w1");
    assert!(is_error && text.contains("you did not start"), "{text}");
}

#[test]
fn a_chain_of_starts_stops_at_the_depth_limit() {
    let (w, starter) = world("assistant", "never");
    // The conversation is the third started down a chain: parent, grandparent, great-grandparent.
    let mut up: Option<ConversationId> = None;
    let mut chain = Vec::new();
    for _ in 0..3 {
        let mut c = block_on(
            w.engine
                .create_conversation(Some(&w.slug), &Default::default()),
        )
        .unwrap();
        c.prepared_by = up.take().map(|conversation| PreparedBy {
            conversation,
            agent: "assistant".into(),
            shared_folder: false,
            started: true,
        });
        up = Some(c.id.clone());
        chain.push(c);
    }
    let mut me = conv_of(&w, &w.conv);
    me.prepared_by = Some(PreparedBy {
        conversation: up.unwrap(),
        agent: "assistant".into(),
        shared_folder: false,
        started: true,
    });
    chain.push(me);
    block_on(w.store.commit(ChangeSet {
        conversations: chain,
        ..Default::default()
    }))
    .unwrap();

    start_call(&w, "t1", "One more.");
    w.provider.push_text("Refused.");
    w.send("Start one more.");
    let (text, is_error) = result_of(&w, "t1");
    assert!(is_error && text.starts_with("too deep"), "{text}");
    assert!(starter.turns().is_empty());
}
