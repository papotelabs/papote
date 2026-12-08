//! A refusal of `run.*` carries a reason code (`error.data.reason`) a plugin branches on, never
//! only its English message.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::callers::Caller;
use papote_core::fakes::{CountingIds, FakeClock};

/// Message ids: the person's view, a view that does not act for the person.
const PERSON: u64 = 1;
const VIEW: u64 = 2;

/// Access for plugin `runner` in `main`, granted `run` when `granted` and `run.person` when
/// `person`, with the two callers entered for the test's life.
fn access(granted: bool, person: bool) -> RunAccess {
    let tables = Arc::new(RunTables::new(
        Arc::new(CountingIds::default()),
        Arc::new(FakeClock::default()),
    ));
    let callers: &'static Callers = Box::leak(Box::default());
    std::mem::forget(callers.enter(PERSON, Caller::Person));
    std::mem::forget(callers.enter(VIEW, Caller::View(None)));
    RunAccess {
        link: RunLink::new(tables),
        granted: Arc::new(move || granted),
        person_granted: Arc::new(move || person),
        callers: callers.clone(),
        settings: Arc::new(|| Some(json!({}))),
        folder: Arc::new(|| None),
        ws: WorkspaceSlug::parse("main").unwrap(),
        plugin: PluginId::parse("runner").unwrap(),
    }
}

async fn ask(access: &RunAccess, serving: Option<u64>, method: &str, params: Value) -> Reply {
    let relayed = json!({ "serving": serving, "params": params });
    reply(access.clone(), method.into(), relayed).await
}

fn reason_of(answer: Reply) -> Option<&'static str> {
    answer.unwrap_err().reason
}

#[tokio::test]
async fn a_refusal_carries_a_reason_code_not_only_words() {
    let refused = access(false, true);
    let listed = ask(&refused, Some(PERSON), RUN_LIST, json!({})).await;
    assert_eq!(reason_of(listed), Some(reason::NOT_GRANTED));

    let a = access(true, false);
    let tick = ask(&a, None, RUN_START, json!({})).await;
    assert_eq!(reason_of(tick), Some(reason::NO_CALLER));
    let view = ask(&a, Some(VIEW), RUN_START, json!({})).await;
    assert_eq!(reason_of(view), Some(reason::NOT_FOR_PERSON));
    let person = ask(&a, Some(PERSON), RUN_START, json!({})).await;
    assert_eq!(reason_of(person), Some(reason::NOT_GRANTED_PERSON));
    let run = json!({ "run": "x_01HZX3K9Q4M7T2B8C5D6E7F8GA" });
    let unknown = ask(&a, None, RUN_FORGET, run).await;
    assert_eq!(reason_of(unknown), Some("unknown-run"));

    // A timer's tick still lists, acting for no one.
    assert!(ask(&a, None, RUN_LIST, json!({})).await.is_ok());
    // Bad params are no refusal of the core: no reason.
    let bad = ask(&a, None, RUN_LIST, json!({ "owner": "person" })).await;
    let bad = bad.unwrap_err();
    assert_eq!((bad.code, bad.reason), (INVALID_PARAMS, None));
}

/// `run.start`'s own refusals carry their code too: the Runner plugin tells a workspace with no
/// folder from the rest by `no-folder`.
#[tokio::test]
async fn a_start_without_a_folder_says_no_folder() {
    let a = access(true, true);
    let start = json!({ "v": 1, "script": "dev", "program": "node" });
    let refused = ask(&a, Some(PERSON), RUN_START, start).await;
    assert_eq!(reason_of(refused), Some(reason::NO_FOLDER));
}
