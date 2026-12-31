// A running run whose agent's turn ended without end_run: stopped, with a note, once the core lists
// its conversation with no turn in progress (or a later turn); kept while its turn goes on, and
// left to the age limit when the core cannot tell. A child of plugin_tests.rs, which holds the
// fixture.
use super::*;
use crate::run_watch::{
    AGENT_AT, AUTO_STOPPED, AUTO_STOPPED_AT, KEEP_STOPPED_DAYS, LIST, RUNNING_HOURS, Seen,
    TURN_ENDED, caller_ref, seen,
};
use std::cell::RefCell;

#[path = "run_watch_pending_tests.rs"]
mod pending_tests;

const SETTINGS: &str = "---\nname: Settings\nscript: dev\n---\n## Goal\nA user opens the settings.\n## Steps\n1. Open the settings\n## Expected\nThe settings open.\n";
const HOUR: u64 = 3_600_000;

/// A core whose `conversation.list` answers what the test set, and counts the requests.
#[derive(Clone)]
struct Core {
    answer: Rc<RefCell<Result<Value, String>>>,
    asked: Rc<Cell<usize>>,
}

impl Conversations for Core {
    fn request(&self, method: &str, params: &Value) -> Result<Value, String> {
        assert_eq!(method, LIST);
        assert_eq!(*params, json!({ "limit": 200 }));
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

    /// The conversations listed now.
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

/// A conversation working in a turn started at `started`.
fn turn_since(id: &str, started: u64) -> Value {
    let turn = json!({ "status": "running", "startedAt": started, "steps": 3, "stepAllowance": 0, "costMicros": 0, "costAllowanceMicros": 0 });
    json!({ "id": id, "title": "QA", "state": "working", "turn": turn })
}

/// A conversation working in a turn started long before the fixture's clock.
fn working(id: &str) -> Value {
    turn_since(id, 1)
}

/// A conversation listed with no turn in progress: the person's turn.
fn idle(id: &str) -> Value {
    json!({ "id": id, "title": "QA", "state": "your-turn" })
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
    core.lists(json!([idle("c_1")]));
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
    assert_eq!(saved[AUTO_STOPPED_AT], f.clock.get());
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
fn a_later_turn_of_the_same_conversation_ends_the_run_until_its_agent_acts_on_it_there() {
    let (mut f, core) = watched();
    core.lists(json!([working("c_1")]));
    let id = begun_in(&mut f, "c_1");
    // The turn that began the run ended; the person sent a message, a new turn works.
    let begun = state(&f, &id)[AGENT_AT].as_u64().unwrap();
    f.clock.set(begun + 60_000);
    core.lists(json!([turn_since("c_1", begun + 30_000)]));
    f.result("runs", json!({}));
    assert_eq!(state(&f, &id)["state"], "stopped");
    // The agent goes on with the run in that turn: it runs again, and stays so.
    f.report(&id, "Save crashes");
    f.clock.set(f.clock.get() + 1000);
    f.result("runs", json!({}));
    assert_eq!(state(&f, &id)["state"], "running");
}

#[test]
fn every_running_run_of_a_batch_stops_with_its_conversations_turn_and_ended_ones_stay() {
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
    // The agent's turn ended before it ended the second run.
    core.lists(json!([idle("c_b")]));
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
    core.lists(json!([idle("c_parent"), working("c_child")]));
    f.result("runs", json!({}));
    assert_eq!(state(&f, &id)["state"], "running");
    core.lists(json!([working("c_parent"), idle("c_child")]));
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
fn a_conversation_the_list_lacks_or_a_refusal_proves_nothing_until_the_age_limit() {
    let (mut f, core) = watched();
    core.lists(json!([working("c_hidden")]));
    let id = begun_in(&mut f, "c_hidden");
    let acted = state(&f, &id)[AGENT_AT].as_u64().unwrap();
    // An automation's hidden run, a deleted conversation or one past the rows answered.
    core.lists(json!([working("c_other")]));
    f.clock.set(acted + RUNNING_HOURS * HOUR);
    f.result("runs", json!({}));
    assert_eq!(state(&f, &id)["state"], "running");
    core.refuses();
    f.result("runs", json!({}));
    assert_eq!(state(&f, &id)["state"], "running");
    f.clock.set(acted + RUNNING_HOURS * HOUR + 1);
    f.result("runs", json!({}));
    let run = state(&f, &id);
    assert_eq!(run["state"], "stopped");
    assert!(run["note"].as_str().unwrap().contains("24 hours"), "{run}");
}

#[test]
fn the_age_limit_counts_from_the_agents_last_act_on_the_run() {
    let (mut f, core) = watched();
    core.refuses();
    let id = f.begin();
    let started = state(&f, &id)["startedAt"].as_u64().unwrap();
    f.clock.set(started + RUNNING_HOURS * HOUR + 1);
    f.result("runs", json!({}));
    assert_eq!(state(&f, &id)["state"], "stopped");
    // The agent comes back: the run runs again, and the limit starts over from now.
    f.report(&id, "Save crashes");
    f.clock.set(f.clock.get() + HOUR);
    f.result("runs", json!({}));
    assert_eq!(state(&f, &id)["state"], "running");
    f.clock.set(f.clock.get() + RUNNING_HOURS * HOUR);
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
fn an_agent_back_at_a_run_stopped_so_finds_it_running_again_and_the_views_hear_it() {
    let (mut f, core) = watched();
    core.lists(json!([working("c_1")]));
    let (a, b) = (begun_in(&mut f, "c_1"), begun_in(&mut f, "c_1"));
    f.report(&a, "Save crashes");
    core.lists(json!([idle("c_1")]));
    f.result("runs", json!({}));
    assert_eq!(state(&f, &a)["state"], "stopped");
    // The person said "go on": the agent reports again (a duplicate, which changes nothing else).
    core.lists(json!([working("c_1")]));
    f.events();
    assert_eq!(f.report(&a, "Save crashes")["skipped"], "duplicate");
    assert_eq!(f.events(), 1, "the reopened run is told to the views");
    let run = state(&f, &a);
    assert_eq!(run["state"], "running");
    for key in ["note", AUTO_STOPPED, AUTO_STOPPED_AT] {
        assert!(run.get(key).is_none(), "{key}: {run}");
    }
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
fn pruning_keeps_a_run_stopped_so_for_a_week_then_drops_it() {
    let (mut f, core) = watched();
    f.settings(json!({ "keepRuns": 1 }));
    core.lists(json!([working("c_1")]));
    let stopped = begun_in(&mut f, "c_1");
    core.lists(json!([idle("c_1")]));
    f.result("runs", json!({}));
    assert_eq!(state(&f, &stopped)["state"], "stopped");
    let exists = |f: &Fixture| f.qa_dir().join("runs").join(&stopped).exists();
    let ended = f.begin();
    f.tool("end_run", json!({ "runId": ended, "state": "done" }));
    assert!(exists(&f), "its agent may still come back to it");
    f.clock.set(f.clock.get() + KEEP_STOPPED_DAYS * 24 * HOUR);
    let newer = f.begin();
    f.tool("end_run", json!({ "runId": newer, "state": "done" }));
    assert!(!exists(&f));
}

#[test]
fn the_callers_conversation_and_the_listed_ones_are_read_with_care() {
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
    let waiting = json!({ "id": "c_3", "state": "needs-you", "turn": {} });
    let rows = json!([turn_since("c_1", 9), { "id": "c_2", "state": "needs-you" }, waiting, { "state": "done" }]);
    let got = seen(&list(rows)).unwrap();
    assert_eq!(got.len(), 3);
    assert_eq!(got["c_1"], Seen::Turn(Some(9)));
    assert_eq!(got["c_2"], Seen::Idle { ended: false });
    assert_eq!(got["c_3"], Seen::Turn(None));
    assert_eq!(seen(&json!("no")), None);
}
