//! A turn on an outside agent (Claude Code), over a fake agent whose segments are scripted.

use super::outside_fake::{Do, FakeAgent};
use super::{ask_input, both};
use crate::card::{
    BudgetChoice, CardAnswer, CardBody, CardStatus, QuestionAnswer, TurnFailedReason,
};
use crate::choice::ProviderKind;
use crate::conversation::{ConversationState, TurnStatus};
use crate::engine::{DEFAULT_SYSTEM_PROMPT, Engine, EngineConfig, Ports};
use crate::fakes::{CountingIds, FakeClock, MemoryStore, RecordingSink, block_on};
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::outside::SessionStart;
use crate::plugin::fake::FakePlugins;
use crate::provider::ProviderErrorKind;
use crate::providers::Providers;
use crate::store::Store;
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::Ordering;

pub(super) struct Cc {
    pub(super) engine: Engine,
    pub(super) store: Arc<MemoryStore>,
    pub(super) agent: Arc<FakeAgent>,
    pub(super) plugins: Arc<FakePlugins>,
    pub(super) conv: ConversationId,
    pub(super) sink: Arc<RecordingSink>,
}

pub(super) fn cc() -> Cc {
    let store = Arc::new(MemoryStore::default());
    let agent = Arc::new(FakeAgent::default());
    let plugins = Arc::new(FakePlugins::default());
    let sink = Arc::new(RecordingSink::default());
    let engine = Engine::new(
        Ports {
            store: store.clone(),
            providers: Providers::new(agent.clone(), "default")
                .with_reason("forced")
                .into(),
            plugins: plugins.clone(),
            clock: Arc::new(FakeClock::default()),
            ids: Arc::new(CountingIds::default()),
            sink: sink.clone(),
        },
        EngineConfig {
            system_prompt: DEFAULT_SYSTEM_PROMPT.into(),
            max_tokens: 1024,
        },
    );
    let slug = block_on(engine.create_workspace("Dev", None)).unwrap().slug;
    let conv = block_on(engine.create_conversation(Some(&slug), &Default::default()))
        .unwrap()
        .id;
    Cc {
        engine,
        store,
        agent,
        plugins,
        conv,
        sink,
    }
}

impl Cc {
    /// The same world, its engine changed by `with` (a builder of [`Engine`]).
    pub(super) fn with_engine(self, with: impl FnOnce(Engine) -> Engine) -> Self {
        Self {
            engine: with(self.engine),
            ..self
        }
    }

    pub(super) fn send(&self, text: &str) -> crate::ids::RunId {
        let run = block_on(self.engine.send(&self.conv, text)).unwrap();
        block_on(self.engine.drive(&run)).unwrap();
        run
    }
    pub(super) fn conversation(&self) -> crate::conversation::Conversation {
        block_on(self.store.conversation(&self.conv))
            .unwrap()
            .unwrap()
    }
    pub(super) fn messages(&self) -> Vec<Message> {
        block_on(self.store.messages(&self.conv)).unwrap()
    }
    pub(super) fn pending_card(&self) -> crate::card::Card {
        let cards = block_on(self.store.cards(&self.conv)).unwrap();
        cards
            .into_iter()
            .find(|c| c.status == Some(CardStatus::Pending))
            .unwrap()
    }
}

fn text_of(m: &Message) -> String {
    m.blocks
        .iter()
        .filter_map(|b| match b {
            Block::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_suggested_next_message_is_kept_when_the_turn_ends_and_spent_by_the_next_send() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Done."),
        Do::EndStep,
        Do::Suggest("  Run the tests  "),
        Do::Finish,
    ]);
    w.send("Fix it");
    assert_eq!(
        w.conversation().next_message.as_deref(),
        Some("Run the tests")
    );

    // A turn that ends with no suggestion leaves none; an empty one counts as none.
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Ok."),
        Do::EndStep,
        Do::Suggest(" "),
        Do::Finish,
    ]);
    w.send("Run the tests");
    assert_eq!(w.conversation().next_message, None);
}

#[test]
fn a_suggestion_is_dropped_when_the_turn_fails() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Suggest("Go on"),
        Do::Fail(ProviderErrorKind::Unavailable),
    ]);
    w.send("Hello");
    assert_eq!(w.conversation().next_message, None);
}

#[test]
fn a_text_turn_is_one_segment_on_a_new_session_priced_on_the_model_that_ran() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Hi "),
        Do::Text("there"),
        Do::Usage(2_000),
        Do::EndStep,
        Do::Finish,
    ]);
    let run = w.send("Hello");

    let req = &w.agent.requests()[0];
    assert_eq!(req.session, SessionStart::New("s-1".into()));
    assert_eq!(req.prompt, "Hello");
    assert_eq!(req.model, "default");
    assert!(req.system.contains("mcp__papote__papote__ask"));
    // The four layers reach an outside agent too, before its tool-names note.
    assert!(
        req.system
            .contains("## Workspace\nYou are working in the workspace \"Dev\"."),
        "{}",
        req.system
    );
    assert_eq!(req.budget_micros, None, "a new workspace has no cost cap");
    let msgs = w.messages();
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[1].status, MessageStatus::Complete);
    assert_eq!(text_of(&msgs[1]), "Hi there");
    let conv = w.conversation();
    assert_eq!(conv.state, ConversationState::YourTurn);
    assert_eq!(
        conv.cost_micros, 2_000,
        "priced on claude-ran, not on default"
    );
    let session = conv.outside_session.unwrap();
    assert_eq!(session.model.as_deref(), Some("claude-ran"));
    assert_eq!(session.synced.as_ref(), Some(&msgs[1].id));
    let turn = block_on(w.store.turn(&run)).unwrap().unwrap();
    assert_eq!((turn.status, turn.steps), (TurnStatus::Completed, 1));
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), 0);
    let options = w.engine.choice_options();
    assert_eq!(options.providers[0].kind, ProviderKind::OutsideAgent);
    assert_eq!(options.providers[0].reason.as_deref(), Some("forced"));
}

#[test]
fn a_tool_call_runs_through_the_engine_and_its_result_goes_back() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("t1", "papote__rename", json!({"title": "Renamed"})),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Step,
        Do::Text("Done."),
        Do::EndStep,
        Do::Finish,
    ]);
    w.send("Rename it");
    let replies = w.agent.replies();
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].0, "t1");
    assert!(!replies[0].2);
    let msgs = w.messages();
    let roles: Vec<Role> = msgs.iter().map(|m| m.role).collect();
    assert_eq!(
        roles,
        [Role::User, Role::Assistant, Role::Tool, Role::Assistant]
    );
    assert!(matches!(&msgs[1].blocks[0], Block::ToolCall { name, .. } if name == "papote.rename"));
    assert_eq!(w.conversation().title, "Renamed");
    // The agent runs its calls itself: stamped on arrival, before its result.
    let Block::ToolCall {
        started_at: Some(started),
        ..
    } = &msgs[1].blocks[0]
    else {
        panic!("an outside agent's call is stamped on arrival");
    };
    assert!(*started <= msgs[2].created_at);
    assert_eq!(w.conversation().message_count, 4);
}

#[test]
fn a_card_ends_the_segment_and_the_answer_resumes_the_session_with_a_note() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("t1", "papote__ask", ask_input()),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Hang,
    ]);
    let run = w.send("Pick one");
    assert_eq!(w.conversation().state, ConversationState::NeedsYou);
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), 1, "the process ends");
    assert!(w.agent.replies().is_empty(), "the call is never answered");

    w.agent.script(vec![
        Do::Step,
        Do::Text("Postgres it is."),
        Do::EndStep,
        Do::Finish,
    ]);
    let card = w.pending_card();
    let answer = CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["Postgres".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    };
    block_on(w.engine.answer_card(&card.id, &answer)).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    let second = &w.agent.requests()[1];
    assert_eq!(second.session, SessionStart::Resume("s-1".into()));
    assert!(second.prompt.contains("- papote.ask (call t1): result:"));
    assert!(second.prompt.contains("Postgres"));
    assert!(
        !second.prompt.contains("Pick one"),
        "the text was already sent"
    );
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
}

#[test]
fn the_cap_reached_at_a_step_holds_its_last_result_and_pauses() {
    let w = cc();
    block_on(w.engine.set_settings(
        &WorkspaceSlug::parse("dev").unwrap(),
        &serde_json::from_value(json!({"maxStepsPerTurn": 1})).unwrap(),
    ))
    .unwrap();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("t1", "papote__rename", json!({"title": "A"})),
        Do::Call("t2", "papote__rename", json!({"title": "B"})),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Ask("t2"),
        Do::Hang,
    ]);
    let run = w.send("Two renames");
    let replies = w.agent.replies();
    assert_eq!(replies.len(), 1, "the first goes back, the last is held");
    assert_eq!(replies[0].0, "t1");
    let tool = w
        .messages()
        .into_iter()
        .find(|m| m.role == Role::Tool)
        .unwrap();
    assert_eq!(tool.blocks.len(), 2, "both results are recorded");
    let card = w.pending_card();
    assert!(matches!(card.body, CardBody::BudgetPaused(_)));
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), 1);

    w.agent
        .script(vec![Do::Step, Do::Text("ok"), Do::EndStep, Do::Finish]);
    let go = CardAnswer::BudgetPaused {
        choice: BudgetChoice::ContinueOnce,
    };
    block_on(w.engine.answer_card(&card.id, &go)).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    let second = &w.agent.requests()[1];
    assert!(
        second.prompt.contains("(call t2): result:"),
        "{}",
        second.prompt
    );
}

#[test]
fn a_failure_raises_turn_failed_and_drops_the_cut_off_text() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Half"),
        Do::Fail(ProviderErrorKind::RateLimit),
    ]);
    w.send("Hi");
    let card = w.pending_card();
    match card.body {
        CardBody::TurnFailed(data) => assert_eq!(data.reason, TurnFailedReason::RateLimit),
        other => panic!("{other:?}"),
    }
    let msgs = w.messages();
    assert_eq!(msgs[1].status, MessageStatus::Interrupted);
    assert!(msgs[1].blocks.is_empty());
}

#[test]
fn a_lost_session_is_replaced_once_from_the_record_with_a_notice() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("One"),
        Do::EndStep,
        Do::Finish,
    ]);
    w.send("First");
    w.agent.script(vec![Do::Lost]);
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Two"),
        Do::EndStep,
        Do::Finish,
    ]);
    w.send("Second");
    let reqs = w.agent.requests();
    assert_eq!(reqs[1].session, SessionStart::Resume("s-1".into()));
    assert_eq!(reqs[2].session, SessionStart::New("s-1".into()));
    assert!(reqs[2].prompt.contains("Person: First\nAssistant: One"));
    assert!(reqs[2].prompt.ends_with("Second"));
    let session = w.conversation().outside_session.unwrap();
    assert!(
        session
            .notice
            .unwrap()
            .contains("no longer had this conversation")
    );
}

#[test]
fn stop_kills_the_segment_and_ends_the_turn() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Half an"),
        Do::Hang,
    ]);
    let run = block_on(w.engine.send(&w.conv, "Long story")).unwrap();
    let (driven, stopped) = both(w.engine.drive(&run), w.engine.stop(&w.conv));
    driven.unwrap();
    assert_eq!(stopped.unwrap(), Some(run.clone()));
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), 1);
    let msgs = w.messages();
    assert_eq!(msgs[1].status, MessageStatus::Stopped);
    let turn = block_on(w.store.turn(&run)).unwrap().unwrap();
    assert_eq!(turn.status, TurnStatus::Stopped);
}

#[test]
fn the_agent_stopping_at_its_budget_pauses_on_the_cost_cap() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Partial"),
        Do::Usage(10),
        Do::EndStep,
        Do::Budget,
    ]);
    w.send("Spend");
    match w.pending_card().body {
        CardBody::BudgetPaused(data) => assert_eq!(data.cap, Some(crate::card::TurnCap::Cost)),
        other => panic!("{other:?}"),
    }
}

/// Sends `text` with a 64×64 PNG on the outside agent and drives the turn; the PNG's bytes.
fn send_image(w: &Cc, text: &str) -> Vec<u8> {
    let bytes = crate::attachment::fixtures::png(64, 64);
    let info = block_on(w.engine.add_attachment(&w.conv, bytes.clone())).unwrap();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Red."),
        Do::EndStep,
        Do::Finish,
    ]);
    let sent = block_on(w.engine.send_with(&w.conv, text, &[info.id])).unwrap();
    block_on(w.engine.drive(&sent.into_turn().unwrap())).unwrap();
    bytes
}

#[test]
fn the_new_messages_images_go_beside_the_prompt_once() {
    let w = cc();
    let bytes = send_image(&w, "What colour?");
    let req = &w.agent.requests()[0];
    assert_eq!(req.prompt, "What colour?");
    assert_eq!(
        req.images,
        vec![crate::outside::SegmentImage {
            mime: crate::attachment::ImageMime::Png,
            data: bytes,
        }]
    );
    // The resumed session holds the image: the next turn sends none.
    w.agent.script(vec![Do::Start("claude-ran"), Do::Finish]);
    w.send("And now?");
    let next = &w.agent.requests()[1];
    assert_eq!(next.session, SessionStart::Resume("s-1".into()));
    assert!(next.images.is_empty());
    assert_eq!(next.prompt, "And now?");
}

#[test]
fn an_image_alone_leaves_the_prompt_empty() {
    let w = cc();
    send_image(&w, "");
    let req = &w.agent.requests()[0];
    assert_eq!((req.prompt.as_str(), req.images.len()), ("", 1));
}

#[test]
fn a_model_that_reads_no_image_is_told_in_the_prompt() {
    let w = cc();
    let patch: crate::choice::ChoicePatch =
        serde_json::from_value(json!({ "model": "blind" })).unwrap();
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    send_image(&w, "What colour?");
    let req = &w.agent.requests()[0];
    assert!(req.images.is_empty());
    assert_eq!(
        req.prompt,
        "[image 64×64 PNG: not sent, this model cannot read images]\nWhat colour?"
    );
    // The record keeps the image.
    assert!(matches!(w.messages()[0].blocks[0], Block::Image { .. }));
}
