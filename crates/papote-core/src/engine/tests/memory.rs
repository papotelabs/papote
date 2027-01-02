//! What the engine keeps in memory for a conversation goes when it is no longer needed: the
//! conversation's browser page is closed when it ends or is purged (or kept as a tab of its own
//! workspace), a deleted workspace's tabs close, and what **Allow once** lent a turn goes with a
//! nested run's end and with a purge of a turn left waiting.

use super::agents::{file, start_with, with_agents};
use super::{World, ask_input, world};
use crate::card::{CardAnswer, QuestionAnswer};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::{ConversationState, TurnStatus};
use crate::engine::lending::Lent;
use crate::engine::lifecycle::DEFAULT_UNDO_WINDOW_MS;
use crate::fakes::block_on;
use crate::ids::{ConversationId, RunId, WorkspaceSlug};
use crate::plugin::browser::{
    AccessLevel, BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, PageAccess,
    PageOwner, ShareDuration, TabId,
};
use crate::plugin::names::GrantOwner;
use crate::plugin::refused::Addition;
use async_trait::async_trait;
use serde_json::json;
use std::sync::{Arc, Mutex};

/// A browser that records the pages it is asked to close.
#[derive(Default)]
struct Pages(Mutex<Vec<PageOwner>>);

impl Pages {
    fn closed(&self) -> Vec<PageOwner> {
        self.0.lock().unwrap().clone()
    }
}

#[async_trait]
impl BrowserSource for Pages {
    async fn call(
        &self,
        _owner: PageOwner,
        _access: PageAccess,
        _request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        Err(BrowserFailure::Failed("not in this test".into()))
    }

    async fn close(&self, owner: &PageOwner) {
        self.0.lock().unwrap().push(owner.clone());
    }
}

fn with_pages(mut w: World) -> (World, Arc<Pages>) {
    let pages = Arc::new(Pages::default());
    w.engine = w.engine.with_browser(pages.clone());
    (w, pages)
}

fn page_of(id: &ConversationId) -> PageOwner {
    PageOwner::Conversation(id.clone())
}

fn other_conversation(w: &World) -> ConversationId {
    block_on(
        w.engine
            .create_conversation(Some(&w.slug), &Default::default()),
    )
    .unwrap()
    .id
}

fn lend_once(w: &World, turn: RunId) {
    w.engine.lend_to_turn(
        turn,
        Lent::new(
            w.slug.clone(),
            GrantOwner::core(),
            Addition::Program("docker".into()),
            None,
        ),
    );
}

fn first_answer() -> CardAnswer {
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
fn a_purge_closes_the_conversations_page_and_no_other() {
    let (w, pages) = with_pages(world());
    let other = other_conversation(&w);
    block_on(w.engine.delete(&w.conv)).unwrap();
    block_on(w.engine.purge_due()).unwrap();
    assert!(pages.closed().is_empty(), "Undo must find its page");

    w.clock.advance(DEFAULT_UNDO_WINDOW_MS);
    block_on(w.engine.purge_due()).unwrap();
    assert_eq!(pages.closed(), [page_of(&w.conv)]);
    assert!(!pages.closed().contains(&page_of(&other)));
}

#[test]
fn ending_closes_the_page_marking_done_does_not() {
    let (w, pages) = with_pages(world());
    block_on(w.engine.set_state(&w.conv, ConversationState::Done)).unwrap();
    assert!(pages.closed().is_empty(), "a done conversation may go on");
    block_on(w.engine.set_state(&w.conv, ConversationState::Ended)).unwrap();
    assert_eq!(pages.closed(), [page_of(&w.conv)]);
}

#[test]
fn the_agent_closing_the_conversation_closes_its_page() {
    let (w, pages) = with_pages(world());
    w.provider
        .push_tool_call("toolu_1", "papote__close", json!({}));
    w.provider.push_text("Closing.");
    w.send("Finish up.");
    assert_eq!(w.conversation().state, ConversationState::Ended);
    assert_eq!(pages.closed(), [page_of(&w.conv)]);
}

/// A browser that keeps pages as tabs: records whose page it kept, in which workspace, and the
/// workspaces whose tabs it closed (answering `tab` for each).
struct Keeper {
    tab: TabId,
    adopted: Mutex<Vec<(PageOwner, Option<WorkspaceSlug>)>>,
    closed: Mutex<Vec<WorkspaceSlug>>,
}

#[async_trait]
impl BrowserSource for Keeper {
    async fn call(
        &self,
        _owner: PageOwner,
        _access: PageAccess,
        _request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        Err(BrowserFailure::Failed("not in this test".into()))
    }

    async fn adopt(&self, owner: &PageOwner, workspace: Option<&WorkspaceSlug>) -> Option<TabId> {
        let kept = (owner.clone(), workspace.cloned());
        self.adopted.lock().unwrap().push(kept);
        Some(self.tab)
    }

    async fn close_workspace(&self, workspace: &WorkspaceSlug) -> Vec<TabId> {
        self.closed.lock().unwrap().push(workspace.clone());
        vec![self.tab]
    }
}

fn with_keeper(mut w: World) -> (World, Arc<Keeper>) {
    let keeper = Arc::new(Keeper {
        tab: TabId(3),
        adopted: Mutex::default(),
        closed: Mutex::default(),
    });
    w.engine = w.engine.with_browser(keeper.clone());
    (w, keeper)
}

#[test]
fn an_ended_conversations_page_is_kept_in_its_own_workspace_or_in_none() {
    let (w, keeper) = with_keeper(world());
    block_on(w.engine.set_state(&w.conv, ConversationState::Ended)).unwrap();
    let homeless = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    block_on(w.engine.set_state(&homeless, ConversationState::Ended)).unwrap();
    assert_eq!(
        *keeper.adopted.lock().unwrap(),
        [
            (page_of(&w.conv), Some(w.slug.clone())),
            // The browser closes it: no Browser tab would show it.
            (page_of(&homeless), None),
        ]
    );
}

#[test]
fn deleting_a_workspace_closes_its_tabs_and_ends_their_shares() {
    let (w, keeper) = with_keeper(world());
    let desk = w.engine.origin_desk();
    desk.tabs
        .share(
            TabId(3),
            &w.conv,
            AccessLevel::Read,
            "a.test",
            ShareDuration::UntilStopped,
        )
        .unwrap();
    block_on(w.engine.delete_workspace(&w.slug, false)).unwrap();
    assert_eq!(
        *keeper.closed.lock().unwrap(),
        std::slice::from_ref(&w.slug)
    );
    assert_eq!(desk.tabs.level_of(&w.conv, TabId(3)), None);
}

#[test]
fn a_purge_drops_what_allow_once_lent_a_turn_left_waiting() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    let run = w.send("Pick one.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    lend_once(&w, run);
    assert_eq!(w.engine.lent_turns(), 1);

    block_on(w.engine.delete(&w.conv)).unwrap();
    w.clock.advance(DEFAULT_UNDO_WINDOW_MS);
    block_on(w.engine.purge_due()).unwrap();
    assert_eq!(w.engine.lent_turns(), 0, "the purged turn's lend stayed");
}

#[test]
fn a_nested_runs_end_drops_what_allow_once_lent_it() {
    let (mut w, files) = with_agents();
    files.0.lock().unwrap().push(file(
        ".papote/agents/helper.md",
        "---\nname: helper\ndescription: Helps.\n---\nHelp the agent that calls you.",
    ));
    start_with(&mut w, "assistant");
    let never = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &never)).unwrap();
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        json!({ "agent": "helper", "task": "Pick a database.", "mode": "nested" }),
    );
    w.provider.push_tool_call("a1", "papote__ask", ask_input());
    w.provider.push_text("SQLite it is.");
    w.provider.push_text("Done.");
    let top = w.send("Choose a database.");

    // Held on the nested run's own question: its turn is lent a program, as Allow once does.
    let question = w.pending_card();
    assert_ne!(question.turn_id, top);
    lend_once(&w, question.turn_id.clone());
    let again = block_on(w.engine.answer_card(&question.id, &first_answer()))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&again)).unwrap();

    assert_eq!(w.turn(&top).status, TurnStatus::Completed);
    assert_eq!(w.turn(&question.turn_id).status, TurnStatus::Completed);
    assert_eq!(w.engine.lent_turns(), 0, "the nested run's lend stayed");
}
