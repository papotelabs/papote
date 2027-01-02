//! `conversation.workingFolder` removed while the server runs (a `git worktree remove` outside
//! the filler): `resolve` is asked again at each turn and at the Retry of a failed turn, so the
//! person gets the `working-folder-failed` card, never a provider error from a missing folder.
//! The helpers are [`super::working_folder`]'s.

use super::ask_input;
use super::working_folder::{answer, card, failing, made, methods, with_filler};
use crate::card::{CardAnswer, CardBody, QuestionAnswer, TurnFailedChoice, WorkingFolderChoice};
use crate::conversation::{ConversationState, TurnStatus};
use crate::fakes::{Script, block_on};
use crate::ids::RunId;
use crate::provider::{ProviderError, ProviderErrorKind};
use serde_json::json;

/// A filler world whose first turn made `.papote/work/a` and completed.
fn after_a_first_turn() -> super::World {
    let w = with_filler();
    w.plugins.push_handler(Ok(made(".papote/work/a")));
    w.provider.push_text("one");
    let run = w.send("Go.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    w
}

fn found_a() -> serde_json::Value {
    json!({ "path": ".papote/work/a", "label": "worktree .papote/work/a" })
}

/// The pending card is `working-folder-failed` with `gone`, and the model was asked `asked`
/// times in all.
fn assert_gone_card(w: &super::World, run: &RunId, asked: usize) {
    assert_eq!(w.turn(run).status, TurnStatus::Waiting);
    let c = card(w);
    let CardBody::WorkingFolderFailed(data) = &c.body else {
        panic!("not working-folder-failed: {c:?}");
    };
    assert_eq!(data.message, "The folder no longer exists");
    assert!(data.gone);
    assert_eq!(w.provider.requests().len(), asked, "no model call");
}

#[test]
fn a_folder_gone_between_two_turns_of_a_session_raises_the_gone_card() {
    let w = after_a_first_turn();
    w.plugins.push_handler(Ok(json!({ "gone": true })));
    let run = w.send("Next.");
    assert_eq!(methods(&w), ["worktree.create", "worktree.resolve"]);
    assert_gone_card(&w, &run, 1);
}

#[test]
fn ended_then_folder_removed_then_reopened_a_message_raises_the_gone_card() {
    let w = after_a_first_turn();
    block_on(w.engine.set_state(&w.conv, ConversationState::Ended)).unwrap();
    block_on(w.engine.set_state(&w.conv, ConversationState::YourTurn)).unwrap();
    w.plugins.push_handler(Ok(json!({ "gone": true })));
    let run = w.send("Back.");
    assert_gone_card(&w, &run, 1);
}

#[test]
fn retry_on_the_gone_card_makes_a_new_folder_and_the_turn_runs() {
    let w = after_a_first_turn();
    w.plugins.push_handler(Ok(json!({ "gone": true })));
    let run = w.send("Next.");
    w.plugins.push_handler(Ok(made(".papote/work/new")));
    w.provider.push_text("two");
    let again = answer(&w, WorkingFolderChoice::Retry);
    block_on(w.engine.drive(&again)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(
        methods(&w),
        ["worktree.create", "worktree.resolve", "worktree.create"]
    );
    assert_eq!(
        w.conversation().working_folder.map(|f| f.path),
        Some(".papote/work/new".into())
    );
}

#[test]
fn a_folder_still_there_goes_on_with_no_card_and_a_resume_asks_nothing_more() {
    let w = after_a_first_turn();
    w.plugins.push_handler(Ok(found_a()));
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.provider.push_text("two");
    let run = w.send("Ask me.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(card(&w).kind(), "question");

    let reply = CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    };
    let resumed = block_on(w.engine.answer_card(&card(&w).id, &reply))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&resumed)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    // Once for the turn: the resume after its card does not ask again.
    assert_eq!(methods(&w), ["worktree.create", "worktree.resolve"]);
    assert_eq!(
        w.conversation().working_folder.map(|f| f.path),
        Some(".papote/work/a".into())
    );
}

#[test]
fn retry_of_a_failed_turn_asks_again_and_raises_the_gone_card() {
    let w = after_a_first_turn();
    w.plugins.push_handler(Ok(found_a()));
    // The folder vanishes during the turn: the agent's program cannot start in it.
    w.provider.push(Script::Refuse(ProviderError::new(
        ProviderErrorKind::Unavailable,
        "could not start claude.exe: The directory name is invalid.",
    )));
    let run = w.send("Next.");
    let failed = card(&w);
    assert!(matches!(failed.body, CardBody::TurnFailed(_)));

    w.plugins.push_handler(Ok(json!({ "gone": true })));
    let retry = CardAnswer::TurnFailed {
        choice: TurnFailedChoice::Retry,
        provider: None,
        model: None,
    };
    let again = block_on(w.engine.answer_card(&failed.id, &retry))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&again)).unwrap();
    assert_eq!(
        methods(&w),
        ["worktree.create", "worktree.resolve", "worktree.resolve"]
    );
    assert_gone_card(&w, &run, 2);
}

#[test]
fn a_filler_that_fails_once_the_folder_was_found_does_not_block_the_turn() {
    let w = after_a_first_turn();
    w.plugins.push_handler(failing("the plugin is busy"));
    w.provider.push_text("two");
    let run = w.send("Next.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(methods(&w), ["worktree.create", "worktree.resolve"]);
    assert!(
        !w.cards()
            .iter()
            .any(|c| matches!(c.body, CardBody::WorkingFolderFailed(_))),
        "no card"
    );
}
