//! A card of a level that asks once a turn covers the later runs of the turn that do the same
//! thing, and says which: the same subcommand of a tool (`git status`), or only the exact line
//! for a shell, an interpreter or a script runner. A command line too long for the card is
//! refused only where a card would be shown.

use super::command::{Cmd, cmd_world, row};
use super::command_gate::gate_answer;
use super::confirm_notify::result_of;
use crate::card_text::ARGUMENTS_MAX;
use crate::choice::ApprovalMode;
use crate::confirm::ConfirmChoice;
use crate::conversation::TurnStatus;
use crate::permission_items::State;
use serde_json::json;

fn details(c: &Cmd) -> String {
    let wire = serde_json::to_value(c.w.pending_card()).unwrap();
    wire["data"]["details"].as_str().unwrap().to_owned()
}

#[test]
fn a_once_a_turn_card_covers_the_same_subcommand_and_says_so() {
    let c = cmd_world();
    c.on_path(&["git"]);
    c.mode(ApprovalMode::AskLarge);
    c.call("t1", json!({ "argv": ["git", "status"] }));
    c.call("t2", json!({ "argv": ["git", "status", "--short"] }));
    c.call("t3", json!({ "argv": ["git", "push"] }));
    c.w.provider.push_text("Done.");
    let run = c.w.send("Go.");
    assert_eq!(c.w.turn(&run).status, TurnStatus::Waiting);
    let text = details(&c);
    assert!(
        text.contains("every later run of ` git status `")
            && text.contains("rest of this turn")
            && text.contains("another subcommand asks again"),
        "{text}"
    );

    gate_answer(&c, ConfirmChoice::Confirm, None);
    // `git status --short` went through on the first card; `git push` asks again.
    assert_eq!(c.w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(c.fake.requests().len(), 2);
    gate_answer(&c, ConfirmChoice::Confirm, None);
    assert_eq!(c.w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(c.fake.requests().len(), 3);
}

#[test]
fn a_shells_once_a_turn_card_covers_only_the_exact_line_and_says_so() {
    let c = cmd_world();
    c.on_path(&["bash"]);
    c.mode(ApprovalMode::AskLarge);
    c.call("t1", json!({ "argv": ["bash", "-c", "ls"] }));
    c.call("t2", json!({ "argv": ["bash", "-c", "ls"] }));
    c.call("t3", json!({ "argv": ["bash", "-c", "pwd"] }));
    c.w.provider.push_text("Done.");
    let run = c.w.send("Go.");
    let text = details(&c);
    assert!(text.contains("this exact command line"), "{text}");
    assert!(!text.contains("every later run"), "{text}");

    gate_answer(&c, ConfirmChoice::Confirm, None);
    // The same line went through; `bash -c pwd` asks again.
    assert_eq!(c.w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(c.fake.requests().len(), 2);
    gate_answer(&c, ConfirmChoice::Confirm, None);
    assert_eq!(c.w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn options_before_the_subcommand_cover_only_the_exact_line() {
    let c = cmd_world();
    c.on_path(&["git"]);
    c.mode(ApprovalMode::AskLarge);
    c.call("t1", json!({ "argv": ["git", "-C", "x", "status"] }));
    c.call("t2", json!({ "argv": ["git", "-C", "x", "push"] }));
    c.w.provider.push_text("Done.");
    let run = c.w.send("Go.");
    gate_answer(&c, ConfirmChoice::Confirm, None);
    assert_eq!(c.w.turn(&run).status, TurnStatus::Waiting, "the push asks");
    assert_eq!(c.fake.requests().len(), 1);
}

fn long_commit() -> serde_json::Value {
    json!({ "argv": ["git", "commit", "-m", "a".repeat(ARGUMENTS_MAX + 100)] })
}

#[test]
fn a_long_command_line_runs_where_the_level_shows_no_card() {
    let c = cmd_world();
    c.on_path(&["git"]);
    c.mode(ApprovalMode::Never);
    c.call("t1", long_commit());
    c.w.provider.push_text("Committed.");
    let run = c.w.send("Commit.");
    assert_eq!(c.w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(c.fake.requests().len(), 1);
    assert!(c.w.cards().is_empty());

    // An Allow row of the person's own on a level that asks lets it through too.
    let c = cmd_world();
    c.on_path(&["git"]);
    c.first_rule(&ApprovalMode::AskEvery, row("program:git", State::Allow));
    c.mode(ApprovalMode::AskEvery);
    c.call("t1", long_commit());
    c.w.provider.push_text("Committed.");
    let run = c.w.send("Commit.");
    assert_eq!(c.w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(c.fake.requests().len(), 1);
}

#[test]
fn a_long_command_line_is_refused_where_a_card_would_have_to_cut_it() {
    let c = cmd_world();
    c.on_path(&["git"]);
    c.mode(ApprovalMode::AskEvery);
    c.call("t1", long_commit());
    c.w.provider.push_text("Refused.");
    let run = c.w.send("Commit.");
    assert_eq!(c.w.turn(&run).status, TurnStatus::Completed);
    assert!(c.fake.requests().is_empty());
    assert!(c.w.cards().is_empty());
    let (text, is_error) = result_of(&c.w, "t1");
    assert!(
        is_error && text.contains("write the long text to a file"),
        "{text}"
    );
}
