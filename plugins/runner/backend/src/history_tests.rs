use super::*;
use crate::testing::temp_dir;

const NOW: u64 = 100 * DAY_MS;

fn ended(id: &str, at: u64, size: u64) -> Value {
    json!({ "id": id, "script": "dev", "startedAt": at, "endedAt": at, "state": "stopped", "log": "kept", "logSize": size })
}

fn live(id: &str, at: u64, size: u64) -> Value {
    json!({ "id": id, "script": "dev", "startedAt": at, "state": "running", "log": "kept", "logSize": size })
}

#[test]
fn past_the_runs_kept_the_oldest_ended_go_never_a_live_one() {
    let mut runs: Vec<Value> = (0..12).map(|i| ended(&format!("x_{i}"), NOW - 1000 + i, 1)).collect();
    runs[0] = live("x_0", NOW - 1000, 1);
    let r = rotate(&mut runs, Keep { runs: 10, days: 14, mib: 16 }, NOW);
    assert_eq!(r.dropped, ["x_1", "x_2"]);
    assert_eq!(runs.len(), 10);
    assert_eq!(runs[0]["id"], "x_0");
}

#[test]
fn an_old_log_goes_and_its_row_stays_marked_removed() {
    let mut runs = vec![ended("x_1", NOW - 20 * DAY_MS, 10), ended("x_2", NOW - DAY_MS, 10)];
    let r = rotate(&mut runs, Keep { runs: 50, days: 14, mib: 16 }, NOW);
    assert_eq!(r.logs_removed, ["x_1"]);
    assert_eq!((runs[0]["log"].clone(), runs[1]["log"].clone()), (json!("removed"), json!("kept")));
}

#[test]
fn past_the_size_kept_the_oldest_ended_logs_go_first() {
    let mib = 1024 * 1024;
    let mut runs = vec![ended("x_1", NOW - 3, 8 * mib), ended("x_2", NOW - 2, 8 * mib), live("x_3", NOW - 1, 8 * mib)];
    let r = rotate(&mut runs, Keep { runs: 50, days: 14, mib: 16 }, NOW);
    assert_eq!(r.logs_removed, ["x_1"]);
    // Twice as much again: the ended one goes, the live one stays even over the bound.
    let mut runs = vec![ended("x_1", NOW - 3, 20 * mib), live("x_3", NOW - 1, 20 * mib)];
    assert_eq!(rotate(&mut runs, Keep { runs: 50, days: 14, mib: 16 }, NOW).logs_removed, ["x_1"]);
    assert_eq!(runs[1]["log"], "kept");
}

#[test]
fn the_settings_keep_their_defaults_when_missing_or_out_of_range() {
    assert_eq!(Keep::from_settings(&json!({})), Keep::default());
    assert_eq!(Keep::from_settings(&json!({ "historyRuns": 5, "logKeepDays": 2, "logKeepMiB": 32 })), Keep { runs: 50, days: 2, mib: 32 });
}

#[test]
fn the_file_reads_back_what_was_written_and_nothing_from_another_format() {
    let dir = temp_dir("history");
    let h = History::new(&dir);
    assert!(h.read().is_empty());
    h.write(&[ended("x_1", 5, 1)]).unwrap();
    assert_eq!(h.read()[0]["id"], "x_1");
    std::fs::write(dir.join(FILE), r#"{"version":9,"runs":[]}"#).unwrap();
    assert!(h.read().is_empty());
}

#[test]
fn a_run_shows_as_the_cores_record_with_its_log() {
    let r = as_run(
        &json!({ "id": "x_1", "script": "dev", "owner": { "kind": "agent", "title": "Fix" }, "startedAt": 5, "state": "failed", "exitCode": 1, "endedAt": 9, "bytes": 3, "dropped": 0, "log": "removed", "logSize": 0 }),
    );
    assert_eq!(
        (r["logBytes"].clone(), r["log"].clone(), r["owner"]["title"].clone(), r["pid"].clone()),
        (json!(3), json!("removed"), json!("Fix"), Value::Null)
    );
    assert!(r.get("stoppedBy").is_none());
}

#[test]
fn a_run_papote_stopped_keeps_who_stopped_it() {
    let core = json!({ "id": "x_1", "script": "dev", "state": "running", "startedAt": 5 });
    let mut r = record_of(&core);
    assert!(r.get("stoppedBy").is_none());
    end_with(&mut r, &json!({ "state": "stopped", "endedAt": 9, "stoppedBy": "worktree-end" }));
    assert_eq!((r["state"].as_str(), r["endedAt"].as_u64(), r["stoppedBy"].as_str()), (Some("stopped"), Some(9), Some("worktree-end")));
    assert_eq!(as_run(&r)["stoppedBy"], "worktree-end");
    // A record started from a core record that already says it keeps it too; a wrong value is left.
    assert_eq!(record_of(&json!({ "id": "x_2", "script": "dev", "stoppedBy": "worktree-end" }))["stoppedBy"], "worktree-end");
    assert!(record_of(&json!({ "id": "x_3", "script": "dev", "stoppedBy": 3 })).get("stoppedBy").is_none());
}
