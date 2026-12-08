use super::*;
use crate::testing::{Desk, FakeCore, temp_dir};
use papote_plugin_sdk::TimerChange;
use std::cell::RefCell;
use std::rc::Rc;

struct Lab {
    pump: Pump,
    core: FakeCore,
    desk: Rc<RefCell<Desk>>,
    out: Outbox,
    data: PathBuf,
}

impl Lab {
    fn new() -> Lab {
        let data = temp_dir("pump");
        let desk = Rc::new(RefCell::new(Desk::default()));
        Lab { pump: Pump::new(&data), core: FakeCore(desk.clone()), desk, out: Outbox::default(), data }
    }

    fn answer(&self, v: Value) {
        self.desk.borrow_mut().answers.push_back(Ok(v));
    }

    /// The core lists `runs`.
    fn list(&self, runs: Value) {
        self.answer(json!({ "runs": runs }));
    }

    /// The core's next `run.read` answer for x_1.
    fn read(&self, chunks: Value, cursor: u64, dropped: u64, state: &str) {
        self.answer(json!({ "chunks": chunks, "cursor": cursor, "dropped": dropped, "run": record("x_1", state, cursor) }));
    }

    fn tick(&mut self) {
        self.pump.tick(&mut self.core, &mut self.out);
    }

    fn asked(&self) -> Vec<(String, Value)> {
        std::mem::take(&mut self.desk.borrow_mut().asked)
    }

    /// The view events sent, `(name, data)`.
    fn events(&mut self) -> Vec<(String, Value)> {
        self.out
            .take()
            .iter()
            .map(|m| {
                let v: Value = serde_json::from_str(m).unwrap();
                (v["params"]["name"].as_str().unwrap().to_owned(), v["params"]["data"].clone())
            })
            .collect()
    }

    fn feeds(&mut self) -> Vec<Value> {
        self.events().into_iter().filter(|(n, _)| n == FEED).map(|(_, d)| d).collect()
    }

    /// The stored log's records, as written.
    fn stored(&self, run: &str) -> Vec<Value> {
        let text = std::fs::read_to_string(self.data.join("logs").join(format!("{run}.log"))).unwrap_or_default();
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
}

fn record(id: &str, state: &str, bytes: u64) -> Value {
    json!({ "id": id, "script": "dev", "owner": { "kind": "person" }, "state": state, "startedAt": 5, "logBytes": bytes, "dropped": 0 })
}

fn chunk(stream: &str, ts: u64, text: &str) -> Value {
    json!({ "stream": stream, "ts": ts, "text": text })
}

#[test]
fn a_tick_stores_what_came_and_sends_it_with_its_place_in_the_file() {
    let mut lab = Lab::new();
    lab.list(json!([record("x_1", "running", 0)]));
    lab.read(json!([chunk("stdout", 2, "one\n"), chunk("stderr", 500, "two\n")]), 8, 0, "running");
    lab.read(json!([]), 8, 0, "running");
    lab.tick();
    let feeds = lab.feeds();
    assert_eq!(feeds.len(), 1);
    assert_eq!(feeds[0]["records"], json!([chunk("stdout", 2, "one\n"), chunk("stderr", 500, "two\n")]));
    let stored = lab.stored("x_1");
    assert_eq!(stored.iter().map(|r| r["c"].as_u64().unwrap()).collect::<Vec<_>>(), [4, 8]);
    let size = std::fs::metadata(lab.data.join("logs/x_1.log")).unwrap().len();
    assert_eq!((feeds[0]["at"].clone(), feeds[0]["next"].clone()), (json!(0), json!(size)));
    // The next tick resumes at the core's cursor and appends after.
    lab.asked();
    lab.read(json!([chunk("stdout", 900, "three\n")]), 14, 0, "running");
    lab.read(json!([]), 14, 0, "running");
    lab.tick();
    assert_eq!(lab.asked()[0].1["cursor"], 8);
    assert_eq!(lab.feeds()[0]["at"], json!(size));
}

#[test]
fn the_end_is_stored_the_history_ended_and_the_core_asked_to_forget() {
    let mut lab = Lab::new();
    lab.list(json!([record("x_1", "running", 0)]));
    let mut end = record("x_1", "failed", 3);
    end["exitCode"] = json!(1);
    let at = now_ms();
    end["endedAt"] = json!(at);
    lab.answer(json!({ "chunks": [chunk("stdout", 2, "hi\n")], "cursor": 3, "dropped": 0, "run": end }));
    lab.tick();
    let stored = lab.stored("x_1");
    assert_eq!(stored.last().unwrap()["end"], json!({ "state": "failed", "exitCode": 1, "endedAt": at }));
    let names: Vec<String> = lab.events().into_iter().map(|(n, _)| n).collect();
    assert!(names.contains(&RUN_ENDED.to_owned()) && names.contains(&HISTORY_CHANGED.to_owned()));
    assert_eq!(lab.asked().last().unwrap(), &("run.forget".to_owned(), json!({ "v": 1, "run": "x_1" })));
    let h = lab.pump.history.read();
    assert_eq!((h[0]["state"].clone(), h[0]["endedAt"].clone(), h[0]["bytes"].clone()), (json!("failed"), json!(at), json!(3)));
    assert!(h[0]["logSize"].as_u64().unwrap() > 0);
    // Nothing left to store: the timer stops.
    assert!(!lab.pump.is_tracked("x_1"));
    assert!(lab.out.timer_changes().iter().any(|c| matches!(c, TimerChange::Stop { .. })));
}

#[test]
fn bytes_the_ring_dropped_are_said_and_counted() {
    let mut lab = Lab::new();
    lab.list(json!([record("x_1", "running", 0)]));
    lab.read(json!([chunk("stdout", 7, "late\n")]), 105, 100, "running");
    lab.read(json!([]), 105, 0, "running");
    lab.tick();
    let records = &lab.feeds()[0]["records"];
    assert_eq!(records[0], json!({ "close": true }));
    assert!(records[1]["lines"][0]["text"].as_str().unwrap().starts_with("100 bytes were not kept"));
    assert_eq!(records[1]["lines"][0]["ts"], 7);
    assert_eq!(lab.stored("x_1").last().unwrap()["c"], 105);
}

#[test]
fn a_run_found_open_in_the_history_and_gone_from_the_core_ended_when_papote_restarted() {
    let mut lab = Lab::new();
    lab.pump.history.write(&[history::record_of(&record("x_1", "running", 0))]).unwrap();
    let at = now_ms();
    lab.pump.logs.append("x_1", &[json!({ "c": 3, "stream": "stdout", "ts": at, "text": "hi\n" })]).unwrap();
    lab.list(json!([]));
    lab.tick();
    let h = lab.pump.history.read();
    assert_eq!((h[0]["state"].clone(), h[0]["endedOnRestart"].clone(), h[0]["endedAt"].clone()), (json!("stopped"), json!(true), json!(at)));
    assert_eq!(lab.stored("x_1").last().unwrap()["end"], json!({ "state": "stopped", "endedOnRestart": true, "endedAt": at }));
}

#[test]
fn a_component_started_again_resumes_from_its_file() {
    let mut lab = Lab::new();
    lab.pump.logs.append("x_1", &[json!({ "c": 30, "stream": "stdout", "ts": 4, "text": "x\n" })]).unwrap();
    // A record cut short by a stop while writing.
    let path = lab.data.join("logs/x_1.log");
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str("{\"c\":40,\"str");
    std::fs::write(&path, text).unwrap();
    lab.list(json!([record("x_1", "running", 30)]));
    lab.read(json!([]), 30, 0, "running");
    lab.tick();
    let asked = lab.asked();
    assert_eq!(asked[1].1["cursor"], 30);
    assert_eq!(lab.stored("x_1").len(), 1);
}

#[test]
fn a_flood_waits_past_the_events_a_tick_sends() {
    let mut lab = Lab::new();
    lab.list(json!([record("x_1", "running", 0)]));
    let big = "\u{1b}".repeat(40_000);
    for i in 0..4 {
        lab.read(json!([chunk("stdout", 1, &big)]), 40_000 * (i + 1), 0, "running");
    }
    lab.tick();
    let feeds = lab.feeds();
    assert!(feeds.len() >= EVENTS_PER_TICK && feeds.len() < EVENTS_PER_TICK + 7, "{}", feeds.len());
    assert!(feeds.iter().all(|f| f.to_string().len() < 64 * 1024));
    // Every event starts where the last ended.
    for w in feeds.windows(2) {
        assert_eq!(w[0]["next"], w[1]["at"]);
    }
}

#[test]
fn a_tick_refused_for_want_of_a_caller_stops_the_timer_for_good() {
    let mut lab = Lab::new();
    lab.pump.arm(&mut lab.out);
    lab.desk.borrow_mut().answers.push_back(Err("run.list: answered only while the plugin serves an agent's tool call".into()));
    lab.tick();
    let sets = |lab: &Lab| lab.out.timer_changes().iter().filter(|c| matches!(c, TimerChange::Every { .. })).count();
    let before = sets(&lab);
    lab.pump.arm(&mut lab.out);
    assert_eq!(sets(&lab), before);
    assert!(lab.out.timer_changes().iter().any(|c| matches!(c, TimerChange::Stop { .. })));
}

#[test]
fn rotation_drops_old_runs_and_removes_logs_past_the_bounds() {
    let mut lab = Lab::new();
    let mut runs = Vec::new();
    for i in 1..=12 {
        let id = format!("x_{i}");
        let mut r = history::record_of(&record(&id, "stopped", 3));
        r["endedAt"] = json!(now_ms());
        runs.push(r);
        lab.pump.logs.append(&id, &[json!({ "c": 3, "stream": "stdout", "ts": 1, "text": "hi\n" })]).unwrap();
    }
    lab.pump.history.write(&runs).unwrap();
    lab.pump.set_keep(Keep { runs: 10, days: 14, mib: 16 }, &mut lab.out);
    let h = lab.pump.history.read();
    assert_eq!(h.len(), 10);
    assert_eq!(h[0]["id"], "x_3");
    assert!(!lab.data.join("logs/x_1.log").exists() && lab.data.join("logs/x_3.log").exists());
}

/// A `run.list` that fails for another reason than the refusal (the core busy, a run being
/// started) keeps the timer: the tick still stores the tracked runs, and the next tick lists again.
#[test]
fn a_list_that_fails_once_keeps_the_timer_and_lists_again() {
    let mut lab = Lab::new();
    lab.pump.arm(&mut lab.out);
    lab.desk.borrow_mut().answers.push_back(Err("run.list: the core is busy".into()));
    lab.tick();
    assert!(!lab.out.timer_changes().iter().any(|c| matches!(c, TimerChange::Stop { .. })), "the timer was stopped");
    lab.asked();
    lab.list(json!([record("x_1", "running", 0)]));
    lab.read(json!([chunk("stdout", 2, "one\n")]), 4, 0, "running");
    lab.read(json!([]), 4, 0, "running");
    lab.tick();
    let asked: Vec<String> = lab.asked().into_iter().map(|(m, _)| m).collect();
    assert_eq!(asked[0], "run.list");
    assert_eq!(lab.stored("x_1").len(), 1, "what the run printed is stored");
}

/// An id read back from `history.json` names a file only when it is a run id, as everywhere else.
#[test]
fn a_lost_run_whose_id_is_not_a_run_id_touches_no_file() {
    let mut lab = Lab::new();
    let mut bad = history::record_of(&record("x_1", "running", 0));
    bad["id"] = json!("../approved");
    lab.pump.history.write(&[bad]).unwrap();
    std::fs::write(lab.data.join("approved.log"), "keep\n").unwrap();
    lab.list(json!([]));
    lab.tick();
    assert_eq!(std::fs::read_to_string(lab.data.join("approved.log")).unwrap(), "keep\n");
    let h = lab.pump.history.read();
    assert_eq!((h[0]["state"].clone(), h[0]["logSize"].clone()), (json!("stopped"), json!(0)), "the file beside the logs was not read as its log");
}
