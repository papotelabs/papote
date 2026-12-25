// A running run whose agent's turn ended without end_run: stopped, with a note, once the core says
// its conversation has no turn in progress; kept while it has one. A child of plugin_tests.rs,
// which holds the fixture.
use super::*;
use crate::run_watch::{AUTO_STOPPED, LIST, RUNNING_HOURS, TURN_ENDED, caller_ref, live_ids};
use std::cell::RefCell;

const SETTINGS: &str = "---\nname: Settings\nscript: dev\n---\n## Goal\nA user opens the settings.\n## Steps\n1. Open the settings\n## Expected\nThe settings open.\n";

/// A core whose `conversation.list` answers what the test set, and counts the requests.
#[derive(Clone)]
struct Core {
    answer: Rc<RefCell<Result<Value, String>>>,
    asked: Rc<Cell<usize>>,
}

impl Conversations for Core {
    fn request(&self, method: &str, params: &Value) -> Result<Value, String> {
        assert_eq!(method, LIST);
        assert_eq!(
            *params,
            json!({ "states": ["working", "needs-you"], "limit": 200 })
        );
        self.asked.set(self.asked.get() + 1);
        self.answer.borrow().clone()
    }
}

impl Core {
    fn new() -> Core {
        Core {
            answer: Rc::new(RefCell::new(Ok(list(json!([]))))),
            asked: Rc::new(Cell::new(0)),
        }
    }

    /// The conversations listed now, every one of them.
    fn lists(&self, rows: Value) {
        *self.answer.borrow_mut() = Ok(list(rows));
    }

    fn refuses(&self) {
        *self.answer.borrow_mut() = Err("conversation.list: not granted conversations.read".into());
    }
}

fn list(rows: Value) -> Value {
    let total = rows.as_array().unwrap().len();
    json!({ "conversations": rows, "total": total, "caps": { "maxStepsPerTurn": 40, "maxCostPerTurn": 2.5 } })
}

const TURN: &str = r#"{ "status": "running", "startedAt": 1, "steps": 3, "stepAllowance": 0, "costMicros": 0, "costAllowanceMicros": 0 }"#;

fn working(id: &str) -> Value {
    json!({ "id": id, "title": "QA", "state": "working", "turn": serde_json::from_str::<Value>(TURN).unwrap() })
}

fn watched() -> (Fixture, Core) {
    let core = Core::new();
    (fixture_with(Box::new(core.clone())), core)
}

/// A run the tab created and attached to `conversation`, begun by its agent there.
fn begun_in(f: &mut Fixture, conversation: &str) -> String {
    f.ensure_scenario();
    f.clock.set(f.clock.get() + 1000);
    let made = f.result("createRun", json!({ "scenario": "sign-in" }));
    let id = made["runId"].as_str().unwrap().to_owned();
    let attached =
        json!({ "runId": id, "conversation": { "id": conversation, "title": "QA: Sign in" } });
    f.result("attachConversation", attached);
    f.call_in(
        conversation,
        "begin_run",
        json!({ "runId": id, "branch": "dev" }),
    );
    id
}

fn state(f: &Fixture, id: &str) -> Value {
    f.file(&format!("runs/{id}/run.json"))
}

#[test]
fn a_run_stays_running_while_its_conversation_works_and_stops_when_its_turn_ends() {
    let (mut f, core) = watched();
    core.lists(json!([working("c_1")]));
    let id = begun_in(&mut f, "c_1");
    assert_eq!(f.result("runs", json!({}))["runs"][0]["state"], "running");
    assert_eq!(f.result("overview", json!({}))["active"], 1);
    // The person's turn: the conversation is no longer listed as working.
    core.lists(json!([]));
    f.clock.set(f.clock.get() + 5000);
    let run = &f.result("runs", json!({}))["runs"][0];
    assert_eq!(run["state"], "stopped");
    assert_eq!(run["note"], TURN_ENDED);
    assert!(
        run.get("endedAt").is_none(),
        "when the turn ended is not known"
    );
    let saved = state(&f, &id);
    assert_eq!(saved["state"], "stopped");
    assert_eq!(saved[AUTO_STOPPED], true);
    assert_eq!(f.result("overview", json!({}))["active"], 0);
    let scenario = &f.result("scenarios", json!({}))["scenarios"][0];
    assert_eq!(scenario["last"]["state"], "stopped");
}

#[test]
fn a_conversation_waiting_on_the_person_mid_turn_keeps_its_run_one_with_no_turn_does_not() {
    let (mut f, core) = watched();
    core.lists(json!([working("c_1"), working("c_2")]));
    let (asks, failed) = (begun_in(&mut f, "c_1"), begun_in(&mut f, "c_2"));
    let mut question = working("c_1");
    question["state"] = json!("needs-you");
    question["waitingOn"] = json!("question");
    let ended_turn =
        json!({ "id": "c_2", "title": "QA", "state": "needs-you", "waitingOn": "other" });
    core.lists(json!([question, ended_turn]));
    f.result("runs", json!({}));
    assert_eq!(state(&f, &asks)["state"], "running");
    assert_eq!(state(&f, &failed)["state"], "stopped");
}

#[test]
fn every_running_run_of_a_batch_stops_with_its_conversation_and_ended_ones_stay() {
    let (mut f, core) = watched();
    f.ensure_scenario();
    std::fs::write(f.qa_dir().join("scenarios/settings.md"), SETTINGS).unwrap();
    let made = f.result(
        "createBatch",
        json!({ "scenarios": ["settings", "sign-in"] }),
    );
    let ids: Vec<String> = serde_json::from_value(made["runIds"].clone()).unwrap();
    let conversation = json!({ "id": "c_b", "title": "QA: 2 scenarios" });
    for id in &ids {
        f.result(
            "attachConversation",
            json!({ "runId": id, "conversation": conversation }),
        );
    }
    core.lists(json!([working("c_b")]));
    for id in &ids {
        f.call_in("c_b", "begin_run", json!({ "runId": id, "branch": "dev" }));
    }
    f.call_in(
        "c_b",
        "end_run",
        json!({ "runId": ids[0], "state": "done" }),
    );
    // The conversation was deleted before the agent ended the second run.
    core.lists(json!([]));
    f.result("runs", json!({}));
    assert_eq!(state(&f, &ids[0])["state"], "done");
    assert!(state(&f, &ids[0]).get("note").is_none());
    assert_eq!(state(&f, &ids[1])["state"], "stopped");
    assert_eq!(state(&f, &ids[1])["note"], TURN_ENDED);
}

#[test]
fn a_run_follows_the_conversation_that_began_it_a_child_of_a_split_batch() {
    let (mut f, core) = watched();
    f.ensure_scenario();
    let made = f.result("createRun", json!({ "scenario": "sign-in" }));
    let id = made["runId"].as_str().unwrap().to_owned();
    let parent = json!({ "id": "c_parent", "title": "QA: 5 scenarios" });
    f.result(
        "attachConversation",
        json!({ "runId": id, "conversation": parent }),
    );
    core.lists(json!([working("c_parent"), working("c_child")]));
    f.call_in(
        "c_child",
        "begin_run",
        json!({ "runId": id, "branch": "dev" }),
    );
    let run = state(&f, &id);
    assert_eq!(run["begunIn"], json!({ "id": "c_child", "title": "QA" }));
    assert_eq!(run["conversation"], parent, "the tab's link stays");
    core.lists(json!([working("c_child")]));
    f.result("runs", json!({}));
    assert_eq!(state(&f, &id)["state"], "running");
    core.lists(json!([working("c_parent")]));
    f.result("runs", json!({}));
    assert_eq!(state(&f, &id)["state"], "stopped");
}

#[test]
fn a_run_begun_from_chat_is_linked_to_its_conversation() {
    let (mut f, core) = watched();
    core.lists(json!([working("c_chat")]));
    f.ensure_scenario();
    let begun = f.call_in("c_chat", "begin_run", run_args());
    let run = state(&f, begun["runId"].as_str().unwrap());
    assert_eq!(
        run["conversation"],
        json!({ "id": "c_chat", "title": "QA" })
    );
    assert_eq!(run["begunIn"], run["conversation"]);
}

#[test]
fn when_the_core_cannot_tell_a_run_stops_only_after_the_age_limit() {
    let (mut f, core) = watched();
    core.lists(json!([working("c_1")]));
    let id = begun_in(&mut f, "c_1");
    let started = state(&f, &id)["startedAt"].as_u64().unwrap();
    let limit = RUNNING_HOURS * 3_600_000;
    core.refuses();
    f.clock.set(started + limit);
    f.result("runs", json!({}));
    assert_eq!(state(&f, &id)["state"], "running");
    // An answer cut at its limit cannot say the conversation is gone either.
    *core.answer.borrow_mut() = Ok(json!({ "conversations": [working("c_other")], "total": 201 }));
    f.result("runs", json!({}));
    assert_eq!(state(&f, &id)["state"], "running");
    f.clock.set(started + limit + 1);
    f.result("runs", json!({}));
    let run = state(&f, &id);
    assert_eq!(run["state"], "stopped");
    assert!(run["note"].as_str().unwrap().contains("24 hours"), "{run}");
}

#[test]
fn a_run_with_no_conversation_stops_after_the_age_limit_even_when_the_core_answers() {
    let (mut f, core) = watched();
    let id = f.begin();
    let started = state(&f, &id)["startedAt"].as_u64().unwrap();
    f.clock.set(started + RUNNING_HOURS * 3_600_000);
    f.result("runs", json!({}));
    assert_eq!(state(&f, &id)["state"], "running");
    f.clock.set(started + RUNNING_HOURS * 3_600_000 + 1);
    core.lists(json!([]));
    f.result("runs", json!({}));
    assert_eq!(state(&f, &id)["state"], "stopped");
}

#[test]
fn the_core_is_asked_only_when_a_run_is_running() {
    let (mut f, core) = watched();
    f.ensure_scenario();
    f.result("createRun", json!({ "scenario": "sign-in" }));
    f.result("runs", json!({}));
    f.result("scenarios", json!({}));
    assert_eq!(core.asked.get(), 0);
    core.lists(json!([working("c_1")]));
    begun_in(&mut f, "c_1");
    let before = core.asked.get();
    f.result("runs", json!({}));
    assert_eq!(core.asked.get(), before + 1);
}

#[test]
fn an_agent_back_at_a_run_stopped_so_finds_it_running_again() {
    let (mut f, core) = watched();
    core.lists(json!([working("c_1")]));
    let (a, b) = (begun_in(&mut f, "c_1"), begun_in(&mut f, "c_1"));
    core.lists(json!([]));
    f.result("runs", json!({}));
    assert_eq!(state(&f, &a)["state"], "stopped");
    // The person said "go on": the agent reports, then ends its runs.
    core.lists(json!([working("c_1")]));
    f.report(&a, "Save crashes");
    let run = state(&f, &a);
    assert_eq!(run["state"], "running");
    assert!(
        run.get("note").is_none() && run.get(AUTO_STOPPED).is_none(),
        "{run}"
    );
    let ended = f.tool(
        "end_run",
        json!({ "runId": b, "state": "done", "summary": "Fine" }),
    );
    assert_eq!(ended["state"], "done");
    assert!(ended.get(AUTO_STOPPED).is_none());
    // A run the agent itself stopped stays ended.
    f.tool("end_run", json!({ "runId": a, "state": "stopped" }));
    let why = f
        .call("end_run", json!({ "runId": a, "state": "done" }))
        .unwrap_err();
    assert!(why.contains("already stopped"), "{why}");
}

#[test]
fn the_callers_conversation_and_the_live_ones_are_read_with_care() {
    assert_eq!(
        caller_ref(&json!({ "id": " c_1 ", "title": " QA " })),
        Some(json!({ "id": "c_1", "title": "QA" }))
    );
    assert_eq!(
        caller_ref(&json!({ "id": "c_1" })),
        Some(json!({ "id": "c_1", "title": "" }))
    );
    for odd in [
        json!(null),
        json!({ "id": "" }),
        json!({ "id": 7 }),
        json!({ "id": "x".repeat(201) }),
    ] {
        assert_eq!(caller_ref(&odd), None, "{odd}");
    }
    let live = live_ids(&list(
        json!([working("c_1"), { "id": "c_2", "state": "needs-you" }]),
    ))
    .unwrap();
    assert!(live.contains("c_1") && !live.contains("c_2"));
    assert_eq!(live_ids(&json!({ "conversations": [] })), None);
    assert_eq!(live_ids(&json!("no")), None);
}
