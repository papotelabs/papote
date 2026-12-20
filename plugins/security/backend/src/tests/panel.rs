//! The Dashboard panel's `summary` (`panel.rs`): it answers from what is kept, starts nothing,
//! reads no content and never a value; and the view event `findings.changed` its panel reads again on.

use serde_json::{Value, json};

use super::{Ran, call, commit_all, github_token, handler, plugin_runs, repo, scan_state, tick, write};
use crate::panel::EVENT;

/// The git commands that read the repository's content: the checks' and the history's.
fn read_content(ran: &Ran) -> bool {
    ["grep", "log", "ls-files", "for-each-ref", "rev-list"].iter().any(|command| ran.git_ran(command))
}

/// The `why` of each `findings.changed` queued since the last call, and empties the outbox.
fn events(p: &mut papote_plugin_sdk::Server<crate::plugin::SecurityPlugin>) -> Vec<String> {
    p.outbox()
        .take()
        .iter()
        .filter_map(|message| serde_json::from_str::<Value>(message).ok())
        .filter(|message| message["method"] == "view.event" && message["params"]["name"] == EVENT)
        .map(|message| message["params"]["data"]["why"].as_str().unwrap_or_default().to_owned())
        .collect()
}

fn section<'a>(answer: &'a Value, key: &str) -> &'a Value {
    answer["sections"].as_array().unwrap().iter().find(|s| s["section"] == key).unwrap()
}

#[test]
fn the_summary_starts_nothing_and_reads_no_content() {
    let lab = repo();
    let (mut p, spawned, runs) = plugin_runs(&lab, json!({ "gitleaks": true }), &[("gitleaks", None)]);

    let answer = handler(&mut p, "summary", json!({})).unwrap();

    assert!(!read_content(&runs.borrow()), "the panel read the repository: {:?}", runs.borrow().gits);
    assert!(runs.borrow().probes.is_empty(), "the panel probed a program");
    assert!(spawned.borrow().is_empty());
    assert!(p.outbox().take_timers().is_empty(), "the panel started the timer");
    assert_eq!(answer["checks"]["state"], "notRun");
    let keys: Vec<&str> = answer["sections"].as_array().unwrap().iter().map(|s| s["section"].as_str().unwrap()).collect();
    assert_eq!(keys, ["secrets", "dependencies", "code", "infrastructure"]);
    assert_eq!(section(&answer, "secrets"), &json!({ "section": "secrets", "open": 0, "severity": null }));
    let gitleaks = scan_state(&answer, "gitleaks");
    assert_eq!(gitleaks, &json!({ "id": "gitleaks", "label": gitleaks["label"], "on": true, "state": "notRun", "fresh": null }));
    assert!(events(&mut p).is_empty(), "a read alone said something changed");
    // Still nothing started.
    assert_eq!(handler(&mut p, "scans", json!({})).unwrap()["checks"]["state"], "notRun");
}

#[test]
fn the_summary_counts_the_open_findings_and_hears_marks_and_ended_checks() {
    let lab = repo();
    let token = github_token();
    write(&lab, "old.txt", &(token.clone() + "\n"));
    commit_all(&lab);
    std::fs::remove_file(lab.ws().join("old.txt")).unwrap();
    commit_all(&lab);
    let (mut p, _, _) = plugin_runs(&lab, json!({}), &[]);

    handler(&mut p, "findings", json!({})).unwrap();
    assert_eq!(events(&mut p), ["scans"], "the checks were asked for");
    let mut heard = Vec::new();
    for _ in 0..20 {
        tick(&mut p);
        heard.extend(events(&mut p));
        if handler(&mut p, "scans", json!({})).unwrap()["checks"]["state"] == "done" {
            break;
        }
    }
    assert!(heard.iter().any(|why| why == "scans"), "the end of the checks was not told: {heard:?}");

    let answer = handler(&mut p, "summary", json!({})).unwrap();
    assert_eq!(section(&answer, "secrets")["open"], 1, "{answer}");
    assert_eq!(section(&answer, "dependencies")["open"], 0);
    assert!(!answer.to_string().contains(&token), "a value reached the panel");
    assert!(answer.get("findings").is_none(), "the panel got the findings themselves");

    let id = handler(&mut p, "findings", json!({})).unwrap()["findings"][0]["id"].as_str().unwrap().to_owned();
    events(&mut p);
    handler(&mut p, "allow", json!({ "id": id, "reason": "a test token" })).unwrap();
    assert_eq!(events(&mut p), ["allowlist"]);
    assert_eq!(section(&handler(&mut p, "summary", json!({})).unwrap(), "secrets")["open"], 0);

    handler(&mut p, "revoke", json!({ "id": id })).unwrap();
    assert_eq!(events(&mut p), ["allowlist"]);
    assert!(handler(&mut p, "revoke", json!({})).is_err());
    assert!(events(&mut p).is_empty(), "a refused take-back was told");
}

#[test]
fn an_agent_scan_or_mark_and_a_settings_change_are_told() {
    let lab = repo();
    let (mut p, _, _) = plugin_runs(&lab, json!({}), &[]);

    call(&mut p, "scan", json!({ "history": false })).unwrap();
    assert_eq!(events(&mut p), ["scans"]);
    call(&mut p, "allow", json!({ "path": "docs/", "reason": "examples" })).unwrap();
    assert_eq!(events(&mut p), ["allowlist"]);
    call(&mut p, "allowlist", json!({})).unwrap();
    assert!(events(&mut p).is_empty());

    let changed = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "changed": ["semgrep"], "settings": { "semgrep": true } } });
    p.handle(&changed.to_string());
    assert_eq!(events(&mut p), ["scans"]);
    p.handle(&changed.to_string());
    assert!(events(&mut p).is_empty(), "the same settings were told again");
}

#[test]
fn the_summary_says_a_repository_it_cannot_read() {
    let lab = repo();
    std::fs::remove_dir_all(lab.ws().join(".git")).unwrap();
    let (mut p, _, _) = plugin_runs(&lab, json!({}), &[]);

    assert!(handler(&mut p, "summary", json!({})).is_err());
}
