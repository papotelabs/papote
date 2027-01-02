//! A conversation's worktree is listed by its conversation's title as it is now
//! (`worktree_titles.rs`): the core's `conversation.list`, scripted by `github_api.rs`, puts the
//! renamed title in the record; a refused list keeps the record's. The core is asked again after a
//! few seconds, after longer when it said the grant is missing, and never by a host with no core.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::finish_tests::{lab, worktree};
use super::github_api::{Core, CoreLog, rig_core};
use super::push_tests::redirected;
use super::{Rig, TempDir, handler};
use crate::host::NO_CONVERSATIONS;
use crate::worktree_titles::{Asked, FRESH_MS, LIST, NOT_GRANTED_MS, due, failed_as, titled};

/// A core that gives every request the same answer (the plugin also asks it for its pull request
/// pills, `conversation.meta.list`).
fn rig(lab: &TempDir, reply: &Result<Value, String>) -> (Rig, Core) {
    let core: Core = Rc::new(RefCell::new(CoreLog { asked: Vec::new(), replies: vec![reply.clone(); 20].into() }));
    let (inner, runs) = redirected(lab, false, false);
    (rig_core(inner, runs, Vec::new(), Some(core.clone())).0, core)
}

fn title(p: &mut Rig) -> Value {
    let answer = handler(p, "worktrees", json!({ "only": "fix" })).unwrap();
    answer["worktrees"][0]["title"].clone()
}

/// The `conversation.list` requests the core was sent.
fn lists(core: &Core) -> Vec<Value> {
    core.borrow().asked.iter().filter(|(method, _)| method == LIST).map(|(_, params)| params.clone()).collect()
}

#[test]
fn a_renamed_conversations_worktree_is_listed_by_its_new_title_and_the_record_keeps_it() {
    let lab = lab();
    let renamed = json!({ "conversations": [{ "id": "c_1", "title": "QA tree one" }, { "id": "c_9", "title": "Other" }], "total": 2 });
    let (mut p, core) = rig(&lab, &Ok(renamed));
    worktree(&mut p, &lab);
    assert_eq!(title(&mut p), "QA tree one");
    assert_eq!(lists(&core), [json!({ "limit": 200 })]);
    let record: Value = serde_json::from_slice(&std::fs::read(lab.path().join("data").join("worktrees.json")).unwrap()).unwrap();
    assert_eq!(record["fix"]["title"], "QA tree one", "{record}");
}

#[test]
fn a_refused_list_keeps_the_records_title_and_is_not_asked_again_at_once() {
    let lab = lab();
    let refused = "conversation.list: plugin git is not granted the workspace's conversations (permissions.host: [\"conversations.read\"])";
    let (mut p, core) = rig(&lab, &Err(refused.to_owned()));
    worktree(&mut p, &lab);
    assert_eq!(title(&mut p), "Fix");
    assert_eq!(title(&mut p), "Fix");
    assert_eq!(lists(&core).len(), 1, "asked once");
}

#[test]
fn the_core_is_asked_again_after_a_while_and_a_refusal_for_the_grant_after_longer() {
    let at = Instant::now();
    let later = |ms: u64| at + Duration::from_millis(ms);
    assert!(due(None, at));
    assert!(!due(Some((at, Asked::Read)), later(FRESH_MS - 1)));
    assert!(due(Some((at, Asked::Read)), later(FRESH_MS)));
    // The grant is read by the core at each request: once granted, the titles come back.
    assert!(!due(Some((at, Asked::NotGranted)), later(FRESH_MS)));
    assert!(due(Some((at, Asked::NotGranted)), later(NOT_GRANTED_MS)));
    assert!(!due(Some((at, Asked::NoCore)), later(NOT_GRANTED_MS * 10)));
    assert_eq!(failed_as("conversation.list: plugin git is not granted the workspace's conversations"), Asked::NotGranted);
    assert_eq!(failed_as(NO_CONVERSATIONS), Asked::NoCore);
    // A failure that may pass is asked again as an answer would be.
    assert_eq!(failed_as("the core did not answer in time"), Asked::Read);
}

#[test]
fn only_live_entries_take_a_title_and_an_empty_one_changes_nothing() {
    let mut record = json!({
        "a": { "conversation": "c_1", "title": "hello" },
        "b": { "conversation": "c_2", "title": "hello", "removed": "2026-01-01T00:00:00Z" },
        "c": { "conversation": "c_3", "title": "hello" },
    });
    let answer = json!({ "conversations": [{ "id": "c_1", "title": " QA tree one " }, { "id": "c_2", "title": "Gone" }, { "id": "c_3", "title": "  " }] });
    let map = record.as_object_mut().unwrap();
    assert!(titled(map, &answer));
    assert_eq!((&map["a"]["title"], &map["b"]["title"], &map["c"]["title"]), (&json!("QA tree one"), &json!("hello"), &json!("hello")));
    assert!(!titled(map, &answer), "nothing changes the second time");
    assert!(!titled(map, &json!({ "items": [] })));
}
