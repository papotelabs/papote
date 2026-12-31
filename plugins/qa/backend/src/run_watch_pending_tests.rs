// A pending run whose attached conversation ended its turn before begin_run: failed with the
// NEVER_BEGUN note. A child of run_watch_tests.rs, which holds the core fake and the helpers.
use super::*;
use crate::run_watch::NEVER_BEGUN;

/// A conversation listed in the ended state, with no turn.
fn ended(id: &str) -> Value {
    json!({ "id": id, "title": "QA", "state": "ended" })
}

/// A conversation waiting on the person in the middle of its turn.
fn asking(id: &str) -> Value {
    let mut row = working(id);
    row["state"] = json!("needs-you");
    row["waitingOn"] = json!("question");
    row
}

/// A pending run the tab created and attached to `conversation`; nobody began it.
fn pending_in(f: &mut Fixture, conversation: &str) -> String {
    let id = pending(f);
    attach(f, &id, conversation);
    id
}

fn pending(f: &mut Fixture) -> String {
    f.ensure_scenario();
    let made = f.result("createRun", json!({ "scenario": "sign-in" }));
    made["runId"].as_str().unwrap().to_owned()
}

fn attach(f: &mut Fixture, id: &str, conversation: &str) {
    let conversation = json!({ "id": conversation, "title": "QA: Sign in" });
    f.result(
        "attachConversation",
        json!({ "runId": id, "conversation": conversation }),
    );
}

/// A pending batch of two runs sharing the conversation `conversation`.
fn pending_batch(f: &mut Fixture, conversation: &str) -> Vec<String> {
    f.ensure_scenario();
    std::fs::write(f.qa_dir().join("scenarios/settings.md"), SETTINGS).unwrap();
    let made = f.result(
        "createBatch",
        json!({ "scenarios": ["settings", "sign-in"] }),
    );
    let ids: Vec<String> = serde_json::from_value(made["runIds"].clone()).unwrap();
    for id in &ids {
        attach(f, id, conversation);
    }
    ids
}

fn listed_state(f: &mut Fixture) -> Value {
    f.result("runs", json!({}))["runs"][0].clone()
}

fn assert_never_begun(f: &mut Fixture, id: &str) {
    f.clock.set(f.clock.get() + 5000);
    let run = listed_state(f);
    assert_eq!(run["state"], "failed");
    assert_eq!(run["note"], NEVER_BEGUN);
    assert_eq!(run["endedAt"], f.clock.get());
    assert!(run.get(AUTO_STOPPED).is_none(), "{run}");
    let saved = state(f, id);
    assert_eq!(saved["state"], "failed");
    assert_eq!(saved["note"], NEVER_BEGUN);
    assert_eq!(saved["endedAt"], f.clock.get());
    assert!(saved.get(AUTO_STOPPED).is_none(), "{saved}");
    assert!(saved.get(AUTO_STOPPED_AT).is_none(), "{saved}");
    let scenario = &f.result("scenarios", json!({}))["scenarios"][0];
    assert_eq!(scenario["last"]["state"], "failed");
    let why = f
        .call("begin_run", json!({ "runId": id, "branch": "dev" }))
        .unwrap_err();
    assert!(why.contains("is failed, not pending"), "{why}");
}

#[test]
fn a_pending_run_whose_conversation_is_listed_idle_fails_as_never_begun() {
    let (mut f, core) = watched();
    let id = pending_in(&mut f, "c_1");
    core.lists(json!([idle("c_1")]));
    assert_never_begun(&mut f, &id);
}

#[test]
fn a_pending_run_whose_conversation_is_ended_fails_as_never_begun() {
    let (mut f, core) = watched();
    let id = pending_in(&mut f, "c_1");
    core.lists(json!([ended("c_1")]));
    assert_never_begun(&mut f, &id);
}

#[test]
fn a_pending_run_stays_pending_while_its_conversation_is_in_a_turn() {
    let (mut f, core) = watched();
    let id = pending_in(&mut f, "c_1");
    for row in [working("c_1"), asking("c_1")] {
        core.lists(json!([row]));
        assert_eq!(listed_state(&mut f)["state"], "pending");
        assert_eq!(state(&f, &id)["state"], "pending");
    }
    // Its agent then begins it.
    f.call_in("c_1", "begin_run", json!({ "runId": id, "branch": "dev" }));
    assert_eq!(state(&f, &id)["state"], "running");
}

#[test]
fn a_pending_run_with_no_conversation_or_an_unlisted_one_or_no_answer_stays_pending() {
    let (mut f, core) = watched();
    let bare = pending(&mut f);
    core.lists(json!([idle("c_1"), ended("c_2")]));
    assert_eq!(listed_state(&mut f)["state"], "pending");
    assert_eq!(core.asked.get(), 0, "nothing to watch, nothing asked");
    attach(&mut f, &bare, "c_gone");
    assert_eq!(listed_state(&mut f)["state"], "pending", "not listed");
    assert_eq!(core.asked.get(), 1);
    core.refuses();
    assert_eq!(listed_state(&mut f)["state"], "pending", "refused");
    assert_eq!(state(&f, &bare)["state"], "pending");
}

#[test]
fn a_pending_run_the_core_cannot_tell_of_still_fails_after_an_hour() {
    let (mut f, core) = watched();
    let id = pending_in(&mut f, "c_1");
    core.refuses();
    f.clock.set(f.clock.get() + HOUR + 1);
    let run = listed_state(&mut f);
    assert_eq!(run["state"], "failed");
    assert_ne!(run["note"], NEVER_BEGUN);
    assert_eq!(state(&f, &id)["state"], "failed");
}

#[test]
fn a_batch_run_waits_for_its_parent_unless_the_conversation_ended() {
    let (mut f, core) = watched();
    let ids = pending_batch(&mut f, "c_b");
    core.lists(json!([idle("c_b")]));
    f.result("runs", json!({}));
    for id in &ids {
        assert_eq!(state(&f, id)["state"], "pending");
    }
    core.lists(json!([working("c_b")]));
    f.result("runs", json!({}));
    assert_eq!(state(&f, &ids[0])["state"], "pending");
    f.clock.set(f.clock.get() + 5000);
    core.lists(json!([ended("c_b")]));
    f.result("runs", json!({}));
    for id in &ids {
        let run = state(&f, id);
        assert_eq!(run["state"], "failed");
        assert_eq!(run["note"], NEVER_BEGUN);
        assert_eq!(run["endedAt"], f.clock.get());
        assert!(run.get(AUTO_STOPPED).is_none(), "{run}");
    }
}

#[test]
fn only_the_ended_state_makes_an_idle_row_ended() {
    let rows = json!([
        ended("c_1"),
        idle("c_2"),
        { "id": "c_3", "state": "needs-you" },
        { "id": "c_4" },
        { "id": "c_5", "state": "ended", "turn": {} },
    ]);
    let got = seen(&list(rows)).unwrap();
    assert_eq!(got["c_1"], Seen::Idle { ended: true });
    assert_eq!(got["c_2"], Seen::Idle { ended: false });
    assert_eq!(got["c_3"], Seen::Idle { ended: false });
    assert_eq!(got["c_4"], Seen::Idle { ended: false });
    assert_eq!(got["c_5"], Seen::Turn(None), "a turn in progress wins");
}
