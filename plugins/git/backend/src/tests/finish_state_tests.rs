//! A discard is bound to the worktree the end dialog showed: the plan's `state` field is sent back,
//! and a file written, changed or committed after the plan makes `end` refuse `changed`.

use serde_json::json;

use super::branch_tests::commit;
use super::finish_tests::{PATH, branches, end_raw, ended, lab, option, plan, refused, worktree};
use super::{plugin, write};

fn state(p: &mut super::Rig) -> serde_json::Value {
    option(&plan(p, "discard", json!({})), "state").expect("the discard plan names the worktree's state")["value"].clone()
}

#[test]
fn a_file_changed_after_the_plan_makes_discard_refuse() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    write(&folder, "c.txt", "one\n");
    let seen = state(&mut p);
    // Same name, same status, other content: the plan listed the file, not this text.
    write(&folder, "c.txt", "two\n");
    let message = refused(&end_raw(&mut p, "discard", json!({ "understand": true, "state": seen })), "changed");
    assert!(message.contains("open it again"), "{message}");
    assert!(folder.exists() && branches(&lab.ws()) == "papote/fix");
    // Looked at again, it goes.
    let again = state(&mut p);
    ended(&end_raw(&mut p, "discard", json!({ "understand": true, "state": again })));
    assert!(!folder.exists());
}

#[test]
fn a_new_file_or_a_new_commit_after_the_plan_makes_discard_refuse() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    let seen = state(&mut p);
    write(&folder, "new.txt", "new\n");
    refused(&end_raw(&mut p, "discard", json!({ "understand": true, "state": seen })), "changed");
    let seen = state(&mut p);
    commit(&folder, "b.txt", "b\n", "Add b");
    refused(&end_raw(&mut p, "discard", json!({ "understand": true, "state": seen })), "changed");
    assert!(folder.exists());
}

#[test]
fn a_discard_that_names_no_state_or_a_wrong_one_is_refused() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    refused(&end_raw(&mut p, "discard", json!({ "understand": true })), "changed");
    refused(&end_raw(&mut p, "discard", json!({ "understand": true, "state": "0000000000000000" })), "changed");
    assert!(folder.exists());
    assert_eq!(PATH, ".papote/work/fix");
}

#[test]
fn an_untouched_worktree_discards_with_its_state() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    write(&folder, "c.txt", "one\n");
    let seen = state(&mut p);
    assert_eq!(seen, state(&mut p), "the state is the same while nothing changes");
    ended(&end_raw(&mut p, "discard", json!({ "understand": true, "state": seen })));
    assert!(!folder.exists());
}
