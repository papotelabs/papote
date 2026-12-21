//! Who marks findings safe: the tool's size, what the committed file's `by` can claim, and the
//! salt that keys finding ids.

use serde_json::{Value, json};

use super::{call, commit_all, plugin, repo, write};
use crate::report::fingerprint;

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

#[test]
fn ids_depend_on_a_salt_kept_in_the_data_folder_and_stay_stable_across_restarts() {
    let lab = repo();
    let _first = plugin(&lab);
    let id = fingerprint(&["file", ".env"]);
    assert!(lab.0.join("data").join(crate::salt::SALT_FILE).is_file());
    assert!(!lab.ws().join(crate::salt::SALT_FILE).exists());

    let _restarted = plugin(&lab);
    assert_eq!(fingerprint(&["file", ".env"]), id);

    std::fs::remove_file(lab.0.join("data").join(crate::salt::SALT_FILE)).unwrap();
    let _fresh = plugin(&lab);
    assert_ne!(fingerprint(&["file", ".env"]), id, "another salt gives other ids");
}
