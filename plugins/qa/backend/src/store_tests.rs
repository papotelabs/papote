use super::*;
use serde_json::json;

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().join("ws/.papote/qa"));
    (dir, store)
}

fn finding(id: &str, run: &str) -> Value {
    json!({ "id": id, "runId": run, "kind": "bug", "title": "T", "state": "new", "fingerprint": "bug:t", "extra": [1] })
}

fn run(id: &str, started: u64, state: &str) -> Value {
    json!({ "id": id, "startedAt": started, "state": state, "branch": "dev" })
}

#[test]
fn nothing_is_stored_until_something_is_saved() {
    let (_dir, s) = store();
    assert!(s.findings().unwrap().is_empty());
    assert!(s.ignored().unwrap().is_empty());
    assert!(s.runs().unwrap().is_empty());
    assert!(!s.dir.exists());
}

#[test]
fn findings_and_ignored_entries_round_trip_with_their_unknown_keys() {
    let (_dir, s) = store();
    let findings = vec![finding("f1", "r1a"), finding("f2", "r1a")];
    s.save_findings(&findings).unwrap();
    assert_eq!(s.findings().unwrap(), findings);
    let text = fs::read_to_string(s.dir.join("findings.json")).unwrap();
    assert!(text.ends_with('\n'));
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap()["version"], 1);
    let ignored = vec![
        json!({ "fingerprint": "bug:t", "title": "T", "kind": "bug", "reason": "r", "ignoredAt": 5 }),
    ];
    s.save_ignored(&ignored).unwrap();
    assert_eq!(s.ignored().unwrap(), ignored);
}

#[test]
fn a_run_round_trips_and_runs_come_newest_first() {
    let (_dir, s) = store();
    s.save_run(&run("r2000a1", 2000, "done")).unwrap();
    s.save_run(&run("r3000a1", 3000, "running")).unwrap();
    s.save_run(&run("r1000a1", 1000, "failed")).unwrap();
    assert_eq!(s.run("r2000a1").unwrap(), run("r2000a1", 2000, "done"));
    let ids: Vec<String> = s
        .runs()
        .unwrap()
        .iter()
        .map(|r| str_of(r, "id").to_owned())
        .collect();
    assert_eq!(ids, ["r3000a1", "r2000a1", "r1000a1"]);
    assert!(s.dir.join("runs/r2000a1/run.json").is_file());
}

#[test]
fn a_write_leaves_no_temporary_file_and_replaces_the_old_text() {
    let (_dir, s) = store();
    s.save_findings(&[finding("f1", "r1a")]).unwrap();
    s.save_findings(&[]).unwrap();
    assert!(s.findings().unwrap().is_empty());
    let names: Vec<String> = fs::read_dir(&s.dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["findings.json"]);
    // A temporary file left by a crash is written over, not read.
    fs::write(s.dir.join("findings.json.tmp"), "half").unwrap();
    s.save_findings(&[finding("f3", "r1a")]).unwrap();
    assert_eq!(s.findings().unwrap().len(), 1);
    assert!(!s.dir.join("findings.json.tmp").exists());
}

#[test]
fn a_failed_write_keeps_the_file_and_names_it() {
    let (_dir, s) = store();
    s.save_findings(&[finding("f1", "r1a")]).unwrap();
    // The temporary file's place is a folder: the write cannot happen.
    fs::create_dir(s.dir.join("findings.json.tmp")).unwrap();
    let why = s.save_findings(&[]).unwrap_err();
    assert!(
        why.starts_with("Could not write .papote/qa/findings.json:"),
        "{why}"
    );
    assert_eq!(s.findings().unwrap().len(), 1);
}

#[test]
fn a_run_id_that_is_not_one_never_reaches_the_file_system() {
    let (_dir, s) = store();
    for id in [
        "",
        "r",
        "x1",
        "r1/../x",
        "..",
        "r1\\x",
        "R1",
        "r1 a",
        "../r1",
        &format!("r1{}", "a".repeat(40)),
    ] {
        assert!(s.run(id).unwrap_err().contains("not a run id"), "{id}");
        assert!(s.remove_run(id).is_err(), "{id}");
        assert!(s.save_run(&run(id, 1, "running")).is_err(), "{id}");
    }
    assert!(!s.dir.exists());
}

#[test]
fn a_run_folder_goes_with_its_evidence() {
    let (_dir, s) = store();
    s.save_run(&run("r1a", 1, "done")).unwrap();
    fs::write(s.dir.join("runs/r1a/shot.png"), "png").unwrap();
    s.remove_run("r1a").unwrap();
    assert!(!s.dir.join("runs/r1a").exists());
    s.remove_run("r1a").unwrap();
}

#[test]
fn a_folder_without_run_json_is_skipped_and_other_names_are_ignored() {
    let (_dir, s) = store();
    s.save_run(&run("r1a", 1, "done")).unwrap();
    fs::create_dir_all(s.dir.join("runs/r2b")).unwrap();
    fs::create_dir_all(s.dir.join("runs/notes")).unwrap();
    fs::write(s.dir.join("runs/readme.txt"), "x").unwrap();
    assert_eq!(s.runs().unwrap().len(), 1);
    assert!(
        s.run("r2b")
            .unwrap_err()
            .contains("runs/r2b/run.json does not exist")
    );
}

#[test]
fn a_file_out_of_shape_is_refused_with_its_name_and_what_is_wrong() {
    let (_dir, s) = store();
    fs::create_dir_all(s.dir.join("runs/r1a")).unwrap();
    let write = |name: &str, text: &str| fs::write(s.dir.join(name), text).unwrap();
    write("findings.json", "[]");
    assert!(
        s.findings()
            .unwrap_err()
            .contains("findings.json has no \"version\": 1")
    );
    write("findings.json", r#"{ "version": 1 }"#);
    assert!(
        s.findings()
            .unwrap_err()
            .contains("has no \"findings\" list")
    );
    write("findings.json", r#"{ "version": 1, "findings": [ 3 ] }"#);
    assert!(
        s.findings()
            .unwrap_err()
            .contains("entry 1 is not an object")
    );
    let odd = r#"{ "version": 1, "findings": [ { "id": "a", "runId": "r", "title": "t", "kind": "bug", "fingerprint": "f", "state": "odd" } ] }"#;
    write("findings.json", odd);
    assert!(s.findings().unwrap_err().contains("has the state \"odd\""));
    write("ignored.json", r#"{ "version": 1, "ignored": [ {} ] }"#);
    assert!(
        s.ignored()
            .unwrap_err()
            .contains("ignored.json: entry 1 has no fingerprint")
    );
    write(
        "runs/r1a/run.json",
        r#"{ "id": "r1a", "branch": "b", "state": "done" }"#,
    );
    assert!(
        s.run("r1a")
            .unwrap_err()
            .contains("runs/r1a/run.json: the run has no startedAt")
    );
    write("runs/r1a/run.json", "nope");
    assert!(
        s.runs()
            .unwrap_err()
            .contains("runs/r1a/run.json is not valid JSON")
    );
}
