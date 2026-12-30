//! The pull request pills' states between two reads of the panel (`pr_states.rs`): the sweep the
//! plugin makes on its next call once the conversation list may have been opened, at most once a
//! minute, one request per repository, and a failed read keeping the state.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::github_api::{Core, CoreLog, Requests, answer, rig_core};
use super::pull_request_tests::with_fix;
use super::push_tests::redirected;
use super::{Rig, TempDir, call, handler};
use crate::host::HttpResponse;
use crate::pr_states::{EVERY, Pace, states_of};

fn core(replies: Vec<Result<Value, String>>) -> Core {
    Rc::new(RefCell::new(CoreLog { asked: Vec::new(), replies: replies.into() }))
}

fn rig_with(lab: &TempDir, answers: Vec<Result<HttpResponse, String>>, core: &Core) -> (Rig, Requests) {
    let (inner, runs) = redirected(lab, false, false);
    let (rig, seen, _) = rig_core(inner, runs, answers, Some(core.clone()));
    (rig, seen)
}

fn item(conversation: &str, repo: &str, number: u64, state: &str) -> Value {
    json!({ "conversation": conversation, "item": {
        "plugin": "git", "key": format!("pr:{repo}#{number}"), "kind": "pull-request", "label": format!("#{number}"), "state": state,
        "data": { "number": number, "repo": repo, "head": "fix", "base": "main" } } })
}

fn graph(nodes: Value) -> Result<HttpResponse, String> {
    answer(200, json!({ "data": { "repository": nodes } }))
}

fn sets(core: &Core) -> Vec<(Value, Value)> {
    let asked = core.borrow().asked.clone();
    asked.iter().filter(|(m, _)| m == "conversation.meta.set").map(|(_, p)| (p["conversation"].clone(), p["item"]["state"].clone())).collect()
}

fn lists(core: &Core) -> usize {
    core.borrow().asked.iter().filter(|(m, _)| m == "conversation.meta.list").count()
}

#[test]
fn the_first_call_after_the_start_brings_the_open_items_up_to_date_one_request_a_repository() {
    let lab = with_fix();
    // #7 merged, #8 now ready for review, #9 (another repository) unreadable, #10 already final.
    let items = vec![item("c_1", "ada/x", 7, "open"), item("c_2", "ada/x", 8, "draft"), item("c_3", "bob/y", 9, "open"), item("c_4", "ada/x", 10, "merged")];
    let core = core(vec![Ok(json!({ "items": items }))]);
    let nodes = json!({ "p7": { "state": "MERGED", "isDraft": false, "merged": true }, "p8": { "state": "OPEN", "isDraft": false, "merged": false } });
    let (mut p, seen) = rig_with(&lab, vec![graph(nodes), Err("no route".to_owned())], &core);
    call(&mut p, "status", json!({})).unwrap();
    assert_eq!(sets(&core), [(json!("c_1"), json!("merged")), (json!("c_2"), json!("open"))]);
    let seen = seen.borrow();
    assert_eq!(seen.len(), 2, "one request for ada/x, one for bob/y");
    let ask = |at: usize| {
        let body = seen[at].json.clone().unwrap();
        (body["variables"].clone(), body["query"].as_str().unwrap().to_owned())
    };
    let (variables, query) = ask(0);
    assert_eq!(variables, json!({ "owner": "ada", "name": "x" }));
    assert!(query.contains("p7:pullRequest(number:7)") && query.contains("p8:pullRequest(number:8)") && !query.contains("number:10"), "{query}");
    assert_eq!(ask(1).0, json!({ "owner": "bob", "name": "y" }));
    // The unreadable repository's item keeps its state: unknown is not closed.
    assert!(sets(&core).iter().all(|(c, _)| c != "c_3"));
}

#[test]
fn it_is_rate_limited_to_once_a_minute_and_never_follows_the_calls_that_refreshed_themselves() {
    let lab = with_fix();
    let core = core(vec![]);
    let (mut p, _) = rig_with(&lab, vec![], &core);
    call(&mut p, "status", json!({})).unwrap();
    assert_eq!(lists(&core), 1);
    // Calls within the minute leave GitHub and the core alone.
    call(&mut p, "status", json!({})).unwrap();
    call(&mut p, "log", json!({})).unwrap();
    assert_eq!(lists(&core), 1);
    // A restart is a first call again.
    let core = self::core(vec![]);
    let (mut p, _) = rig_with(&lab, vec![graph(json!({ "pullRequests": { "totalCount": 0, "nodes": [] } }))], &core);
    // The panel's own read counts as the sweep: it lists once for itself, and no more after.
    handler(&mut p, "pulls.summary", json!({})).unwrap();
    assert_eq!(lists(&core), 1);
    call(&mut p, "status", json!({})).unwrap();
    assert_eq!(lists(&core), 1);
}

#[test]
fn a_failed_read_or_a_missing_pull_request_keeps_the_state() {
    let lab = with_fix();
    for refused in
        [answer(403, json!({ "message": "rate limit" })), Err("timed out".to_owned()), graph(json!({ "p7": null })), answer(200, json!("not an object"))]
    {
        let core = core(vec![Ok(json!({ "items": [item("c_1", "ada/x", 7, "open")] }))]);
        let (mut p, seen) = rig_with(&lab, vec![refused], &core);
        call(&mut p, "status", json!({})).unwrap();
        assert_eq!(seen.borrow().len(), 1);
        assert!(sets(&core).is_empty(), "unknown is not closed");
    }
}

#[test]
fn a_core_that_keeps_no_conversations_costs_nothing() {
    let lab = with_fix();
    let (inner, runs) = redirected(&lab, false, false);
    let (mut p, seen, _) = rig_core(inner, runs, vec![], None);
    call(&mut p, "status", json!({})).unwrap();
    assert!(seen.borrow().is_empty());
}

#[test]
fn states_are_read_from_githubs_answer_and_what_it_leaves_out_is_unknown() {
    let body = json!({ "data": { "repository": {
        "p1": { "state": "OPEN", "isDraft": true, "merged": false },
        "p2": { "state": "OPEN", "isDraft": false, "merged": false },
        "p3": { "state": "CLOSED", "isDraft": false, "merged": false },
        "p4": { "state": "CLOSED", "isDraft": false, "merged": true },
        "p5": { "state": "MERGED", "isDraft": false, "merged": true },
        "p6": null,
        "p7": { "state": "SURPRISE" },
    } } });
    let response = HttpResponse { status: 200, body: body.to_string().into_bytes() };
    let states = states_of(&response, &[1, 2, 3, 4, 5, 6, 7, 8]);
    let mut got: Vec<(u64, &str)> = states.into_iter().collect();
    got.sort_unstable();
    assert_eq!(got, [(1, "draft"), (2, "open"), (3, "closed"), (4, "merged"), (5, "merged")]);
    for response in [HttpResponse { status: 500, body: body.to_string().into_bytes() }, HttpResponse { status: 200, body: b"<html>".to_vec() }] {
        assert!(states_of(&response, &[1, 2]).is_empty());
    }
}

#[test]
fn the_pace_allows_the_first_sweep_then_one_a_minute() {
    let start = Instant::now();
    let mut pace = Pace::default();
    assert!(pace.take(start));
    assert!(!pace.take(start + Duration::from_secs(30)));
    assert!(!pace.take(start + EVERY - Duration::from_millis(1)));
    assert!(pace.take(start + EVERY));
    // A read that settled the items counts as a sweep.
    pace.done(start + Duration::from_secs(100));
    assert!(!pace.take(start + Duration::from_secs(130)));
    assert!(pace.take(start + Duration::from_secs(161)));
}

#[test]
fn at_most_five_repositories_and_fifty_pull_requests_a_request_are_asked() {
    let lab = with_fix();
    let mut items: Vec<Value> = (1..=7).map(|r| item("c_r", &format!("o/r{r}"), 1, "open")).collect();
    items.extend((1..=60).map(|n| item(&format!("c_{n}"), "ada/x", n, "open")));
    let core = core(vec![Ok(json!({ "items": items }))]);
    let (mut p, seen) = rig_with(&lab, vec![], &core);
    call(&mut p, "status", json!({})).unwrap();
    let seen = seen.borrow();
    assert_eq!(seen.len(), 5, "five repositories at most");
    // `o/r1` to `o/r5` come first in the list: ada/x is never reached.
    assert!(seen.iter().all(|r| r.json.as_ref().unwrap()["variables"]["owner"] == "o"));
    drop(seen);
    let core = self::core(vec![Ok(json!({ "items": (1..=60).map(|n| item(&format!("c_{n}"), "ada/x", n, "open")).collect::<Vec<_>>() }))]);
    let (mut p, seen) = rig_with(&lab, vec![], &core);
    call(&mut p, "status", json!({})).unwrap();
    let seen = seen.borrow();
    let query = seen[0].json.as_ref().unwrap()["query"].as_str().unwrap();
    assert_eq!(query.matches("pullRequest(number:").count(), 50);
}
