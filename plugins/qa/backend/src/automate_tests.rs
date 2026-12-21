// The automation Run QA: listed for the core, relayed, answered, and its runs ended. A child of
// plugin_tests.rs, which holds the fixture and the faked core.
use super::*;
use crate::prompt::{Settings, prompt};
use papote_plugin_sdk::TimerChange;

const RETRY_ID: &str = "automation.retry";

fn notes(f: &mut Fixture) -> Vec<Value> {
    let sent = f.server.outbox().take();
    sent.iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

/// The `view.event`s queued, `(name, data)`, taken.
fn view_events(f: &mut Fixture) -> Vec<(String, Value)> {
    notes(f)
        .into_iter()
        .filter(|m| m["method"] == "view.event")
        .map(|m| {
            (
                m["params"]["name"].as_str().unwrap().to_owned(),
                m["params"]["data"].clone(),
            )
        })
        .collect()
}

fn tell(f: &mut Fixture, method: &str, params: Value) {
    let note = json!({ "jsonrpc": "2.0", "method": method, "params": params });
    assert!(f.server.handle(&note.to_string()).is_none());
}

/// The waits of the timer's starts since the last call.
fn waits(f: &mut Fixture) -> Vec<u32> {
    let changes = f.server.outbox().take_timers();
    let every = changes.into_iter().filter_map(|c| match c {
        TimerChange::Every { id, every_ms } if id == RETRY_ID => Some(every_ms),
        _ => None,
    });
    every.collect()
}

fn finished(key: &str, ok: bool, extra: Value) -> Value {
    let mut p = json!({ "key": key, "run": "ar_1", "conversation": "c_9", "ok": ok });
    for (k, v) in extra.as_object().unwrap() {
        p[k] = v.clone();
    }
    p
}

#[test]
fn the_entry_is_listed_at_the_first_message_and_never_twice() {
    let mut f = fixture();
    assert!(f.core.synced().is_empty());
    f.result("overview", json!({}));
    let sent = f.core.synced();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].as_array().unwrap().len(), 1);
    let entry = &sent[0][0];
    assert_eq!(entry["key"], "run-qa");
    assert_eq!(entry["title"], "Run QA");
    assert_eq!(entry["agent"], "qa.tester");
    assert_eq!(entry["trigger"], json!({ "kind": "manual" }));
    assert_eq!(entry["prompt"], json!(prompt(&Settings::default())));
    let events = view_events(&mut f);
    assert!(
        events
            .iter()
            .any(|(n, d)| n == "automation" && d["states"][0]["key"] == "run-qa")
    );
    // Another message, the same settings, a setting the entry does not hold: nothing sent.
    f.result("runs", json!({}));
    f.settings(json!({ "instances": 1, "keepRuns": 5 }));
    f.tool("last_run", json!({}));
    assert_eq!(f.core.synced().len(), 1);
}

#[test]
fn the_settings_that_come_first_are_listed_once() {
    let mut f = fixture();
    f.settings(json!({ "target": "plugin", "video": "off" }));
    f.result("overview", json!({}));
    let sent = f.core.synced();
    assert_eq!(sent.len(), 1);
    let text = sent[0][0]["prompt"].as_str().unwrap();
    assert!(text.contains("workspace's own plugin") && text.contains("never record"));
}

#[test]
fn a_setting_that_changes_the_entry_lists_it_again() {
    let mut f = fixture();
    f.result("overview", json!({}));
    f.settings(json!({ "instances": 3 }));
    let sent = f.core.synced();
    assert_eq!(sent.len(), 2);
    assert!(sent[1][0]["prompt"].as_str().unwrap().contains("3 copies"));
    f.settings(json!({ "instances": 3, "costCapUsd": 0.5 }));
    assert_eq!(f.core.synced().len(), 3);
    f.settings(json!({ "instances": 3, "costCapUsd": 0.5 }));
    assert_eq!(f.core.synced().len(), 3);
}

#[test]
fn a_refused_list_is_tried_again_on_a_timer_that_waits_longer_each_time() {
    let mut f = fixture();
    f.core.refuse.set(true);
    f.result("overview", json!({}));
    assert_eq!(waits(&mut f), [30_000]);
    f.core.refuse.set(false);
    tell(&mut f, "papote/timer", json!({ "id": RETRY_ID }));
    assert_eq!(f.core.synced().len(), 2);
    // Taken: no more tries, and the timer is stopped.
    assert!(waits(&mut f).is_empty());
    tell(&mut f, "papote/timer", json!({ "id": RETRY_ID }));
    assert_eq!(f.core.synced().len(), 2);
}

#[test]
fn the_tries_double_their_wait_and_stop() {
    let mut f = fixture();
    f.core.down.set(true);
    f.result("overview", json!({}));
    let mut all = waits(&mut f);
    // The timer ticks only while it is set: five tries, the fifth sets no other.
    for _ in 0..5 {
        tell(&mut f, "papote/timer", json!({ "id": RETRY_ID }));
        all.extend(waits(&mut f));
    }
    assert_eq!(all, [30_000, 60_000, 120_000, 240_000, 480_000]);
    assert_eq!(f.core.count("automation.sync"), 6);
    // Another timer's tick does nothing.
    tell(&mut f, "papote/timer", json!({ "id": "other" }));
    assert_eq!(f.core.count("automation.sync"), 6);
}

#[test]
fn the_core_asks_for_the_entry_as_the_settings_make_it_now() {
    let mut f = fixture();
    f.settings(json!({ "instances": 2 }));
    let got = f.result("automation.current", json!({ "key": "run-qa" }));
    let settings = Settings {
        instances: 2,
        ..Settings::default()
    };
    assert_eq!(got["automation"], crate::automate::entry(&settings));
    assert_eq!(got["automation"]["prompt"], json!(prompt(&settings)));
    let other = f.result("automation.current", json!({ "key": "other" }));
    assert_eq!(other, json!({ "automation": null }));
    assert!(f.error("automation.current", json!({})).contains("key"));
}

#[test]
fn the_cores_changes_are_relayed_to_the_views() {
    let mut f = fixture();
    f.result("overview", json!({}));
    view_events(&mut f);
    let states = json!([{ "key": "run-qa", "approved": true, "hash": "h" }]);
    tell(&mut f, "automation.changed", json!({ "states": states }));
    assert_eq!(
        view_events(&mut f),
        [("automation".to_owned(), json!({ "states": states }))]
    );
    tell(&mut f, "automation.changed", json!({}));
    assert!(view_events(&mut f).is_empty());
}

#[test]
fn the_view_asks_for_the_state_and_hears_why_there_is_none() {
    let mut f = fixture();
    let ok = f.result("automation", json!({}));
    assert_eq!(ok["state"]["key"], "run-qa");
    assert!(ok.get("unavailable").is_none() && ok.get("refused").is_none());
    let asked = f.core.calls.borrow().last().cloned().unwrap();
    assert_eq!(
        asked,
        ("automation.state".to_owned(), json!({ "keys": ["run-qa"] }))
    );

    f.core.down.set(true);
    let down = f.result("automation", json!({}));
    assert_eq!(down["state"], Value::Null);
    assert!(
        down["unavailable"]
            .as_str()
            .unwrap()
            .contains("not granted"),
        "{down}"
    );
}

#[test]
fn a_refused_entry_is_listed_again_when_the_view_asks() {
    let mut f = fixture();
    f.core.refuse.set(true);
    let refused = f.result("automation", json!({}));
    assert_eq!(refused["refused"]["reason"], "unknown-agent");
    assert_eq!(refused["state"], Value::Null);
    f.core.refuse.set(false);
    let before = f.core.synced().len();
    let taken = f.result("automation", json!({}));
    assert_eq!(f.core.synced().len(), before + 1);
    assert_eq!(taken["state"]["key"], "run-qa");
    assert!(taken.get("refused").is_none());
}

#[test]
fn stopping_ends_the_running_run_as_stopped() {
    let mut f = fixture();
    let id = f.begin();
    f.clock.set(1_009_000);
    f.events();
    let got = f.result("stopRun", json!({ "runId": id }));
    assert_eq!(got["stoppedAutomation"], true);
    assert_eq!(got["run"]["state"], "stopped");
    assert_eq!(got["run"]["endedAt"], 1_009_000);
    assert_eq!(f.events(), 1);
    assert_eq!(f.tool("last_run", json!({}))["state"], "stopped");
    let stop = ("automation.stop".to_owned(), json!({ "key": "run-qa" }));
    assert_eq!(f.core.calls.borrow().last().unwrap(), &stop);
    // A new run can begin: the stuck one is out of the way.
    f.begin();
}

#[test]
fn stopping_a_run_that_ended_answers_it_as_it_is() {
    let mut f = fixture();
    let id = f.begin();
    f.clock.set(1_004_000);
    f.tool("end_run", json!({ "runId": id, "state": "done" }));
    f.clock.set(1_008_000);
    let got = f.result("stopRun", json!({ "runId": id }));
    assert_eq!(got["run"]["state"], "done");
    assert_eq!(got["run"]["endedAt"], 1_004_000);
    assert!(
        f.error("stopRun", json!({ "runId": "r1nope0" }))
            .contains("does not exist")
    );
    assert!(
        f.error("stopRun", json!({ "runId": "../x" }))
            .contains("not a run id")
    );
}

#[test]
fn a_core_that_cannot_stop_does_not_keep_the_run_running() {
    let mut f = fixture();
    let id = f.begin();
    f.core.stop_fails.set(true);
    let got = f.result("stopRun", json!({ "runId": id }));
    assert_eq!(got["stoppedAutomation"], false);
    assert_eq!(got["run"]["state"], "stopped");
    f.core.down.set(true);
    let again = f.result("stopRun", json!({}));
    assert_eq!(again, json!({ "run": null, "stoppedAutomation": false }));
}

#[test]
fn a_run_the_agent_left_running_is_ended_when_the_automation_ends() {
    let mut f = fixture();
    let id = f.begin();
    f.events();
    let note = finished("run-qa", true, json!({ "text": "All checked." }));
    assert_eq!(
        f.result("automation.finished", note),
        json!({ "written": true })
    );
    assert_eq!(f.events(), 1);
    let run = f.tool("last_run", json!({}));
    assert_eq!(run["id"], json!(id));
    assert_eq!(run["state"], "failed");
    assert!(
        run["note"]
            .as_str()
            .unwrap()
            .contains("without calling end_run")
    );
    assert_eq!(run["conversation"], "c_9");
    assert_eq!(run["summary"], "All checked.");
    assert!(run["endedAt"].is_u64());
}

#[test]
fn a_stopped_or_failed_automation_ends_its_run_so() {
    let mut f = fixture();
    f.begin();
    let stopped = finished("run-qa", false, json!({ "error": "Stopped", "text": "no" }));
    f.result("automation.finished", stopped);
    let run = f.tool("last_run", json!({}));
    assert_eq!(run["state"], "stopped");
    assert_eq!(run["conversation"], "c_9");
    assert!(run.get("summary").is_none() && run.get("note").is_none());

    f.begin();
    let failed = finished("run-qa", false, json!({ "error": "The model refused" }));
    f.result("automation.finished", failed);
    let run = f.tool("last_run", json!({}));
    assert_eq!(run["state"], "failed");
    assert!(run["note"].as_str().unwrap().contains("The model refused"));
}

#[test]
fn a_run_the_agent_ended_keeps_its_state_and_gets_the_conversation_and_summary() {
    let mut f = fixture();
    let id = f.begin();
    f.tool("end_run", json!({ "runId": id, "state": "done" }));
    let text = "é".repeat(9000);
    f.result(
        "automation.finished",
        finished("run-qa", true, json!({ "text": text })),
    );
    let run = f.tool("last_run", json!({}));
    assert_eq!(run["state"], "done");
    assert_eq!(run["conversation"], "c_9");
    assert_eq!(run["summary"].as_str().unwrap().chars().count(), 8000);
}

#[test]
fn an_end_with_no_run_or_for_another_key_changes_nothing() {
    let mut f = fixture();
    let none = f.result("automation.finished", finished("run-qa", true, json!({})));
    assert_eq!(none, json!({ "written": true }));
    let id = f.begin();
    f.events();
    let other = f.result("automation.finished", finished("p_other", true, json!({})));
    assert_eq!(other, json!({ "written": true, "dropped": true }));
    assert_eq!(f.events(), 0);
    assert_eq!(f.tool("last_run", json!({}))["state"], "running");
    assert_eq!(f.tool("last_run", json!({}))["id"], json!(id));
}

#[test]
fn the_conversation_the_core_reports_is_kept_on_the_running_run() {
    let mut f = fixture();
    let id = f.begin();
    *f.core.running.borrow_mut() = Some("c_7".into());
    f.events();
    let states = json!([f.core.state()]);
    tell(&mut f, "automation.changed", json!({ "states": states }));
    assert_eq!(f.events(), 1);
    assert_eq!(f.tool("last_run", json!({}))["conversation"], "c_7");
    // Kept once: a later state does not move it, nor tell the views again.
    *f.core.running.borrow_mut() = Some("c_8".into());
    let later = json!([f.core.state()]);
    tell(&mut f, "automation.changed", json!({ "states": later }));
    assert_eq!(f.events(), 0);
    assert_eq!(f.tool("last_run", json!({}))["conversation"], "c_7");
    // The view's state answer does the same for a run begun after.
    f.tool("end_run", json!({ "runId": id, "state": "done" }));
    f.begin();
    f.result("automation", json!({}));
    assert_eq!(f.tool("last_run", json!({}))["conversation"], "c_8");
}
