//! `papote.create_workspace` on an outside agent (Claude Code), over the fake agent: a
//! segment's tools, instructions and folder are fixed when it starts, so the move ends the
//! segment, its result held as a handoff's, and the next one, in the same turn, is the
//! workspace's. It lists `papote.call_agent`, which the result asks for, runs in the
//! workspace's folder, and opens a new session read from Papote's record: the agent keeps a
//! session by the folder it ran in, so Home's is not found from there.

use super::ask_input;
use super::create_workspace::{FakeFolders, folders, root};
use super::outside::{Cc, cc};
use super::outside_fake::Do;
use super::request_tool_outside::{listed, reply_to};
use crate::agent_file::Tier;
use crate::agents::WORKSPACE_CONFIGURATOR;
use crate::call_agent::CALL_AGENT;
use crate::card::{CardAnswer, QuestionAnswer};
use crate::conversation::{ConversationState, TurnStatus};
use crate::create_workspace::{CREATE_WORKSPACE, FolderError, GIT_MISSING};
use crate::fakes::block_on;
use crate::message::Block;
use crate::outside::SessionStart;
use crate::tiers::SavedTier;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// `cc`'s world, its conversation outside any workspace and its engine wired to `folders`.
fn home(folders: &Arc<FakeFolders>) -> Cc {
    let mut w = cc().with_engine(|e| e.with_workspace_folders(folders.clone()));
    w.conv = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    w
}

fn diet_plan() -> Value {
    json!({ "name": "Diet plan", "folder": { "kind": "new" } })
}

/// The folder of the workspace `diet_plan` makes.
fn diet_plan_folder() -> String {
    Path::new(&root()).join("diet-plan").display().to_string()
}

/// What the agent does once it holds a result: one more step, then the end of its turn.
fn says(text: &'static str) -> [Do; 4] {
    [Do::Step, Do::Text(text), Do::EndStep, Do::Finish]
}

/// The result Papote's record holds for call `id`: its text and whether it is an error.
fn recorded(w: &Cc, id: &str) -> Option<(String, bool)> {
    w.messages()
        .into_iter()
        .flat_map(|m| m.blocks)
        .find_map(|b| match b {
            Block::ToolResult {
                tool_call_id,
                content,
                is_error,
                ..
            } if tool_call_id.0 == id => Some((content, is_error)),
            _ => None,
        })
}

#[test]
fn the_move_ends_the_segment_and_the_next_one_is_the_workspaces_and_hands_over() {
    let f = folders();
    let w = home(&f);
    // The tier the configurator's file asks for, mapped: its turn starts without a card.
    w.engine.provider_set().replace_saved_tiers(vec![SavedTier {
        provider: "claude-code".into(),
        tier: Tier::Best,
        model: "default".into(),
    }]);
    let mut first = vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("t1", "papote__create_workspace", diet_plan()),
        Do::EndStep,
        Do::Ask("t1"),
    ];
    // Never read: the segment ends at `t1`. Given the result under Home's list, the agent
    // could only say that it has no tool to hand over with.
    first.extend(says("I have no tool to hand the conversation over."));
    w.agent.script(first);
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call(
            "t2",
            "papote__call_agent",
            json!({ "agent": WORKSPACE_CONFIGURATOR, "task": "Plan my meals", "mode": "handoff" }),
        ),
        Do::EndStep,
        Do::Ask("t2"),
        Do::Hang,
    ]);
    w.agent.script(says("What do you eat in a week?").to_vec());
    let run = w.send("Plan my meals");

    let requests = w.agent.requests();
    assert_eq!(
        requests.len(),
        3,
        "Home's segment, the workspace's, the configurator's, in one turn"
    );
    let turn = block_on(w.engine.turn(&run)).unwrap();
    assert_eq!(turn.status, TurnStatus::Completed);
    let (before, after) = (&requests[0], &requests[1]);
    assert_eq!(reply_to(&w, "t1"), None, "held, as a handoff's result");
    assert_eq!(
        w.agent.killed.load(Ordering::SeqCst),
        2,
        "the move ends a segment, then the handoff"
    );

    // The tools: Home's list, then the workspace's.
    let (create, call) = (CREATE_WORKSPACE.to_owned(), CALL_AGENT.to_owned());
    assert!(listed(before).contains(&create) && !listed(before).contains(&call));
    assert!(listed(after).contains(&call) && !listed(after).contains(&create));
    // The folder: none outside any workspace, then the workspace's.
    assert_eq!(before.working_folder, None);
    assert_eq!(
        after.working_folder.as_deref(),
        Some(diet_plan_folder().as_str())
    );
    // The instructions: the Home file, then the workspace's Assistant.
    let home_file = crate::agents::home().body.as_str();
    assert!(before.system.contains(home_file));
    assert!(!after.system.contains(home_file), "{}", after.system);
    assert!(after.system.contains("## Workspace\n"));
    assert!(
        after
            .system
            .contains(crate::agents::assistant().body.as_str())
    );
    // The session: a new one, which reads the request and the result from Papote's record.
    assert_eq!(before.session, SessionStart::New("s-1".into()));
    assert_eq!(
        after.session,
        SessionStart::New("s-1".into()),
        "Home's session is not resumed from the workspace's folder"
    );
    for said in [
        "Person: Plan my meals",
        "Result: Created the workspace \"Diet plan\" (slug diet-plan",
        "`agent` `papote.workspace-configurator`, `mode` `handoff`",
    ] {
        assert!(after.prompt.contains(said), "{said}: {}", after.prompt);
    }
    assert!(after.prompt.ends_with("continue the task."));

    // The handoff the result asks for goes through, and the configurator resumes that session.
    let (text, is_error) = recorded(&w, "t2").unwrap();
    assert!(!is_error, "{text}");
    let conv = w.conversation();
    assert_eq!(conv.agent, WORKSPACE_CONFIGURATOR);
    assert_eq!(conv.state, ConversationState::YourTurn);
    assert_eq!(requests[2].session, SessionStart::Resume("s-1".into()));
    let configurator = crate::agents::workspace_configurator().body.as_str();
    assert!(requests[2].system.contains(configurator));
    assert_eq!(conv.outside_session.unwrap().notice, None);
}

#[test]
fn a_call_of_the_same_step_runs_after_the_move_and_the_new_session_has_no_notice() {
    let f = folders();
    let w = home(&f);
    let mut first = vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("t1", "papote__create_workspace", diet_plan()),
        // Offered in a workspace only: it runs as the workspace's Assistant's.
        Do::Call("t2", "papote__list_conversations", json!({})),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Ask("t2"),
    ];
    first.extend(says("Never read."));
    w.agent.script(first);
    let mut second = vec![Do::Start("claude-ran")];
    second.extend(says("Your workspace is ready."));
    w.agent.script(second);
    let run = w.send("Plan my meals");

    let turn = block_on(w.engine.turn(&run)).unwrap();
    assert_eq!(turn.status, TurnStatus::Completed);
    let requests = w.agent.requests();
    assert_eq!(requests.len(), 2, "the turn goes on in a second segment");
    assert!(
        w.agent.replies().is_empty(),
        "neither result reaches the segment that ended: {:?}",
        w.agent.replies()
    );
    let (text, is_error) = recorded(&w, "t2").unwrap();
    assert!(!is_error, "run before the next segment: {text}");
    assert!(
        requests[1]
            .prompt
            .contains("Assistant called papote.list_conversations"),
        "{}",
        requests[1].prompt
    );
    // The turn ends in the session the move opened: a session lost would leave its notice.
    assert_eq!(requests[1].session, SessionStart::New("s-1".into()));
    let conv = w.conversation();
    assert_eq!(conv.outside_session.unwrap().notice, None);
    assert_eq!(conv.agent, "assistant");
}

#[test]
fn a_move_made_when_the_turn_resumes_opens_a_new_session_too() {
    let f = folders();
    let w = home(&f);
    // The question's card ends the segment before `t2` runs: it runs when the turn resumes,
    // before any segment.
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("t1", "papote__ask", ask_input()),
        Do::Call("t2", "papote__create_workspace", diet_plan()),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Hang,
    ]);
    let run = w.send("Plan my meals");
    assert_eq!(w.conversation().workspace, None);
    assert!(w.conversation().outside_session.is_some());

    let mut second = vec![Do::Start("claude-ran")];
    second.extend(says("Your workspace is ready."));
    w.agent.script(second);
    let answer = CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    };
    block_on(w.engine.answer_card(&w.pending_card().id, &answer)).unwrap();
    block_on(w.engine.drive(&run)).unwrap();

    let requests = w.agent.requests();
    assert_eq!(requests.len(), 2);
    assert!(listed(&requests[1]).contains(&CALL_AGENT.to_owned()));
    assert_eq!(
        requests[1].working_folder.as_deref(),
        Some(diet_plan_folder().as_str())
    );
    assert_eq!(requests[1].session, SessionStart::New("s-1".into()));
    assert!(
        requests[1].prompt.contains("Result: Created the workspace"),
        "{}",
        requests[1].prompt
    );
    assert_eq!(w.conversation().outside_session.unwrap().notice, None);
}

#[test]
fn a_failed_create_workspace_is_answered_in_the_same_segment() {
    let f = folders();
    *f.answer.lock().unwrap() = Some(Err(FolderError::GitMissing));
    let w = home(&f);
    let mut only = vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call(
            "t1",
            "papote__create_workspace",
            json!({ "name": "R", "folder": { "kind": "clone", "url": "https://h/r" } }),
        ),
        Do::EndStep,
        Do::Ask("t1"),
    ];
    only.extend(says("Git is missing: install it, or choose a folder."));
    w.agent.script(only);
    let run = w.send("Clone my repository");

    let turn = block_on(w.engine.turn(&run)).unwrap();
    assert_eq!(turn.status, TurnStatus::Completed);
    assert_eq!(reply_to(&w, "t1"), Some((GIT_MISSING.to_owned(), true)));
    assert_eq!(w.agent.requests().len(), 1, "an error ends no segment");
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), 0);
    let conv = w.conversation();
    assert_eq!(conv.workspace, None);
    assert!(conv.outside_session.is_some(), "the session is kept");
}
