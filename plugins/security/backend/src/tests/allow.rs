//! Who marks findings safe: the tool's size and what the committed file's `by` can claim.

use serde_json::{Value, json};

use super::{call, commit_all, plugin, repo, write};

#[test]
fn the_allow_tool_is_sized_large_so_the_approval_level_asks() {
    let manifest: Value = serde_json::from_str(include_str!("../../../plugin.json")).unwrap();
    assert_eq!(manifest["tools"]["allow"]["size"], "large");
}

#[test]
fn a_by_person_in_the_committed_file_is_shown_as_the_files_claim_not_as_the_person() {
    let lab = repo();
    write(&lab, "fixtures/.env", "A=1\n");
    commit_all(&lab);
    write(&lab, ".papote/security-allow.json", r#"{"accepted":[{"path":"fixtures/","reason":"test data","by":"person","at":"2026-10-01"}]}"#);
    let mut p = plugin(&lab);

    let answer = call(&mut p, "scan", json!({ "history": false })).unwrap();

    assert_eq!(answer["findings"][0]["accepted"]["by"], "file");
}

#[test]
fn an_entry_the_agent_tool_writes_is_recorded_as_agent() {
    let lab = repo();
    let mut p = plugin(&lab);
    let listed = call(&mut p, "allow", json!({ "path": "fixtures/", "reason": "test data" })).unwrap();
    assert_eq!(listed["accepted"][0]["by"], "agent");
}
