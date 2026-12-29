// Pruning against "Run all": runs the person has not begun never cost the history. Only begun runs
// take a `keepRuns` slot; a pending run neither counts nor goes; one that expired without ever being
// begun is limited apart. A child of plugin_tests.rs, which holds the fixture.
use super::*;

const PAGES: usize = 25;
const HISTORY: usize = 20;

fn exists(f: &Fixture, id: &str) -> bool {
    f.qa_dir().join("runs").join(id).exists()
}

fn page_ids() -> Vec<String> {
    (0..PAGES).map(|i| format!("page-{i}")).collect()
}

fn ids_of(list: &Value) -> Vec<String> {
    let list = list.as_array().unwrap();
    list.iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect()
}

/// 25 scenarios `page-*`, and 20 finished runs of "Sign in", oldest first, each with a finding
/// and its screenshot.
fn history(f: &mut Fixture) -> Vec<String> {
    f.ensure_scenario();
    for i in 0..PAGES {
        let text = format!(
            "---\nname: Page {i}\nscript: dev\n---\n## Goal\nG\n## Steps\n1. Open\n## Expected\nE\n"
        );
        std::fs::write(f.qa_dir().join(format!("scenarios/page-{i}.md")), text).unwrap();
    }
    (0..HISTORY)
        .map(|i| {
            let id = f.begin();
            f.report(&id, &format!("Problem {i}"));
            f.tool("end_run", json!({ "runId": id, "state": "done" }));
            id
        })
        .collect()
}

/// The runs of `finished` still there whole: their folder, screenshot and finding.
fn kept(f: &mut Fixture, finished: &[String]) -> Vec<String> {
    let findings = f.result("findings", json!({}))["findings"].clone();
    let findings = findings.as_array().unwrap();
    finished
        .iter()
        .filter(|id| {
            let finding = findings.iter().any(|x| x["runId"] == json!(id));
            let shot = f.qa_dir().join("runs").join(id).join("a.png").exists();
            assert_eq!(
                finding, shot,
                "{id}: its finding and its screenshot go together"
            );
            shot
        })
        .cloned()
        .collect()
}

fn run_count(f: &mut Fixture) -> usize {
    let runs = f.result("runs", json!({ "limit": 1000 }))["runs"].clone();
    runs.as_array().unwrap().len()
}

fn batch(f: &mut Fixture) -> Vec<String> {
    f.clock.set(f.clock.get() + 1000);
    ids_of(&f.result("createBatch", json!({ "scenarios": page_ids() }))["runIds"])
}

/// Papote restarted: a new backend over the same folder, with the same clock.
fn restart(f: &mut Fixture) {
    let now = Rc::clone(&f.clock);
    let (mut n, mut m) = (100, 0);
    let qa = Qa::new(
        Store::new(f.qa_dir()),
        Sources {
            now: Box::new(move || now.get()),
            finding_id: Box::new(move || {
                n += 1;
                format!("f_{n}")
            }),
            run_suffix: Box::new(move || {
                m += 1;
                format!("z{m}")
            }),
        },
    );
    f.server = Server::new(qa);
}

#[test]
fn a_batch_that_is_never_begun_deletes_nothing_even_once_dropped() {
    let mut f = fixture();
    let finished = history(&mut f);
    let runs = batch(&mut f);
    assert_eq!(kept(&mut f, &finished), finished);
    assert_eq!(run_count(&mut f), HISTORY + PAGES);
    for run in &runs {
        f.result("dropRun", json!({ "runId": run }));
    }
    assert_eq!(kept(&mut f, &finished), finished);
    assert_eq!(run_count(&mut f), HISTORY);
}

#[test]
fn each_begin_of_a_batch_deletes_only_what_the_setting_allows_oldest_first() {
    let mut f = fixture();
    let finished = history(&mut f);
    let runs = batch(&mut f);
    for (k, run) in runs.iter().enumerate() {
        f.clock.set(f.clock.get() + 1000);
        f.tool("begin_run", json!({ "runId": run, "branch": "dev" }));
        let gone = (k + 1).min(HISTORY);
        assert_eq!(
            kept(&mut f, &finished),
            finished[gone..].to_vec(),
            "after {} begun",
            k + 1
        );
        for other in &runs {
            assert!(exists(&f, other), "{other}: a pending or running run stays");
        }
    }
}

#[test]
fn a_start_refused_for_some_or_all_runs_of_a_batch_deletes_nothing() {
    let mut f = fixture();
    let finished = history(&mut f);
    let runs = batch(&mut f);
    for run in &runs[..10] {
        f.result("dropRun", json!({ "runId": run }));
    }
    assert_eq!(kept(&mut f, &finished), finished);
    f.tool("begin_run", json!({ "runId": runs[10], "branch": "dev" }));
    assert_eq!(kept(&mut f, &finished), finished[1..].to_vec());
    for run in &runs[11..] {
        f.result("dropRun", json!({ "runId": run }));
    }
    assert_eq!(kept(&mut f, &finished), finished[1..].to_vec());
}

#[test]
fn runs_of_createrun_cost_nothing_until_one_is_begun() {
    let mut f = fixture();
    let finished = history(&mut f);
    let mut runs = Vec::new();
    for page in page_ids() {
        f.clock.set(f.clock.get() + 1000);
        let made = f.result("createRun", json!({ "scenario": page }));
        runs.push(made["runId"].as_str().unwrap().to_owned());
    }
    assert_eq!(kept(&mut f, &finished), finished);
    for run in &runs[1..] {
        f.result("dropRun", json!({ "runId": run }));
    }
    assert_eq!(kept(&mut f, &finished), finished);
    f.tool("begin_run", json!({ "runId": runs[0], "branch": "dev" }));
    assert_eq!(kept(&mut f, &finished), finished[1..].to_vec());
    assert!(exists(&f, &runs[0]));
}

#[test]
fn a_restart_loses_nothing_and_runs_that_expired_unbegun_take_no_slot_of_the_history() {
    let mut f = fixture();
    let finished = history(&mut f);
    let runs = batch(&mut f);
    restart(&mut f);
    assert_eq!(kept(&mut f, &finished), finished);
    assert_eq!(run_count(&mut f), HISTORY + PAGES);
    f.clock.set(f.clock.get() + 61 * 60_000);
    let listed = f.result("runs", json!({ "limit": 1000 }))["runs"].clone();
    let failed = listed
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["state"] == "failed" && r.get("branch").is_none())
        .count();
    assert_eq!(failed, PAGES, "the batch's runs expired, never begun");
    assert_eq!(kept(&mut f, &finished), finished);
    f.tool("begin_run", run_args());
    assert_eq!(
        kept(&mut f, &finished),
        finished[1..].to_vec(),
        "the begun run takes one slot, no more"
    );
    // The expired ones are limited apart: the newest `keepRuns` of them stay.
    let left = runs.iter().filter(|r| exists(&f, r)).count();
    assert_eq!(left, HISTORY);
}

/// `n` runs of "Sign in" begun and ended, oldest first, each with a finding `Problem <i>`.
fn ended_runs(f: &mut Fixture, n: usize) -> Vec<String> {
    (0..n)
        .map(|i| {
            let id = f.begin();
            f.report(&id, &format!("Problem {i}"));
            f.tool("end_run", json!({ "runId": id, "state": "done" }));
            id
        })
        .collect()
}

#[test]
fn an_unreadable_findings_file_never_stops_begin_run_and_deletes_nothing() {
    let mut f = fixture();
    f.settings(json!({ "keepRuns": 3 }));
    let older = ended_runs(&mut f, 2);
    std::fs::write(f.qa_dir().join("findings.json"), "not json").unwrap();
    // Under the setting, no run goes: findings.json is not even read.
    let third = f.begin();
    f.tool("end_run", json!({ "runId": third, "state": "done" }));
    // Past it, the oldest would go, but its findings cannot be read: nothing is deleted.
    let fourth = f.begin();
    for id in older.iter().chain([&third, &fourth]) {
        assert!(exists(&f, id), "{id} is kept");
    }
    let run = f.file(&format!("runs/{fourth}/run.json"));
    assert_eq!(run["state"], "running", "the scenario is played");
}

/// Holds `path` open the way no one may delete it (Windows), as an indexer or a viewer may.
#[cfg(windows)]
fn locked(path: &std::path::Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .unwrap()
}

#[cfg(windows)]
#[test]
fn a_run_folder_that_cannot_be_deleted_keeps_its_findings_and_the_others_still_go() {
    let mut f = fixture();
    let old = ended_runs(&mut f, 4);
    f.settings(json!({ "keepRuns": 3 }));
    // The two oldest go, newest first: old[1] fails, old[0] still goes.
    let lock = locked(&f.qa_dir().join(format!("runs/{}/run.json", old[1])));
    let begun = f.begin();
    drop(lock);
    let findings = f.result("findings", json!({}));
    let titles = titles(&findings);
    assert!(exists(&f, &old[1]), "the locked run stays");
    assert!(titles.contains(&"Problem 1".to_owned()), "{titles:?}");
    assert!(!exists(&f, &old[0]), "the other old run goes");
    assert!(!titles.contains(&"Problem 0".to_owned()), "{titles:?}");
    assert!(exists(&f, &old[2]) && exists(&f, &old[3]) && exists(&f, &begun));
}
