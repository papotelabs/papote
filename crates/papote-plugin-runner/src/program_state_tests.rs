// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use std::sync::atomic::Ordering;

use papote_core::permission_items::Item;
use papote_core::plugin::live_grant::LiveGrant;

use super::super::tests::{Lab, lab, request, shell};
use super::super::{RUNS_FOLDER, run};
use super::*;
use crate::plugin::bindings::papote::plugin::process::RunError;

/// A lab granted the shell, `gone` (no recorded path), `moved` (its file is gone), `fallback`
/// (optional, its file gone too) and `semgrep` (optional, never found: no path). `trivy` is
/// blocked; `curl` and `gemini` are in neither list (`gemini` an optional program left
/// unticked).
fn granted() -> Lab {
    let lab = lab();
    let nowhere = lab.data.join("no-such-program");
    lab.broker.set_live(LiveGrant {
        programs: vec![
            shell().0,
            GrantedProgram::new("gone", None),
            GrantedProgram::new("moved", Some(nowhere.clone())),
            GrantedProgram::new("fallback", Some(nowhere)).optional(),
            GrantedProgram::new("semgrep", None).optional(),
        ],
        blocked_programs: vec![Item::parse("program:trivy").unwrap()],
        ..LiveGrant::default()
    });
    lab
}

const MISSING: [&str; 4] = ["gone", "moved", "fallback", "semgrep"];

#[test]
fn the_four_states_are_told_apart() {
    let lab = granted();
    let status = |name: &str| status_of(&lab.broker, name);
    assert_eq!(status(&shell().0.name), ProgramStatus::Ready);
    for missing in MISSING {
        assert_eq!(status(missing), ProgramStatus::Missing, "{missing}");
    }
    assert_eq!(status("trivy"), ProgramStatus::Blocked);
    for not_granted in ["curl", "gemini", ""] {
        let got = status(not_granted);
        assert_eq!(got, ProgramStatus::NotGranted, "{not_granted}");
    }
}

/// `program-state-of`, for a component built before `program-status-of`, answers as before:
/// a blocked program is not granted.
#[test]
fn the_older_query_reads_blocked_as_not_granted() {
    let lab = granted();
    let state = |name: &str| state_of(&lab.broker, name);
    assert_eq!(state(&shell().0.name), ProgramState::Ready);
    assert_eq!(state("semgrep"), ProgramState::Missing);
    for name in ["trivy", "curl"] {
        assert_eq!(state(name), ProgramState::NotGranted, "{name}");
    }
}

/// A live update moves each state at once: blocking, unblocking, granting and removing while
/// the runner runs, as the host's `grant.update` sends them.
#[test]
fn a_live_update_changes_the_state_at_once() {
    let lab = granted();
    let status = |name: &str| status_of(&lab.broker, name);
    lab.broker.set_live(LiveGrant {
        programs: vec![GrantedProgram::new("trivy", None).optional()],
        blocked_programs: vec![Item::parse("program:sem*").unwrap()],
        ..LiveGrant::default()
    });
    assert_eq!(
        status("trivy"),
        ProgramStatus::Missing,
        "unblocked, granted"
    );
    assert_eq!(
        status("semgrep"),
        ProgramStatus::Blocked,
        "blocked by a glob"
    );
    assert_eq!(
        status(&shell().0.name),
        ProgramStatus::NotGranted,
        "removed"
    );
    lab.broker.set_live(LiveGrant::default());
    for name in ["trivy", "semgrep"] {
        assert_eq!(status(name), ProgramStatus::NotGranted, "{name}");
    }
}

/// The query writes nothing to the core, whatever the state and even during a tool call
/// (where a run of `curl` reports its refusal), and prepares no run. That it sends no
/// `grant.ask` either is checked against a core that answers, in `tests/process.rs`.
#[test]
fn the_query_reports_nothing_and_starts_nothing() {
    let lab = granted();
    lab.broker.set_in_tool_call(true);
    lab.broker.set_serving(Some(7));
    let shell = shell().0.name;
    let names = [shell.as_str(), "trivy", "curl", "gemini"];
    for name in MISSING.iter().chain(&names) {
        let _status = status_of(&lab.broker, name);
        let _state = state_of(&lab.broker, name);
    }
    let lines = lab.captured.lines();
    assert!(lines.is_empty(), "{lines:?}");
    assert!(!lab.data.join(RUNS_FOLDER).exists(), "no run was prepared");
    assert_eq!(lab.broker.run_count.load(Ordering::Relaxed), 0);
}

/// The query and a run share one rule: a run of what the query calls missing ends as
/// `program-missing` (an optional one with no Detect-again notice: its report has no
/// `program-missing:` reason), and one of what it calls blocked or not granted is still refused
/// and reported with `notGranted`, as before the query existed.
#[tokio::test]
async fn a_run_still_answers_and_reports_what_the_query_only_says() {
    use papote_core::plugin::missing_program::PROGRAM_MISSING;
    let lab = granted();
    for name in MISSING {
        let got = run(&lab.broker, request(name, vec![]), None).await;
        assert!(matches!(got, Err(RunError::ProgramMissing(_))), "{got:?}");
    }
    let lines = lab.captured.lines();
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert!(lines[0].contains(PROGRAM_MISSING) && lines[1].contains(PROGRAM_MISSING));
    for optional in &lines[2..] {
        assert!(!optional.contains(PROGRAM_MISSING), "{optional}");
    }
    for name in ["trivy", "gemini"] {
        let got = run(&lab.broker, request(name, vec![]), None).await;
        assert!(matches!(got, Err(RunError::NotGranted(_))), "{got:?}");
    }
    let lines = lab.captured.lines();
    assert_eq!(lines.len(), 6, "{lines:?}");
    for refused in &lines[4..] {
        assert!(refused.contains(r#""notGranted":true"#), "{refused}");
        assert!(refused.contains(r#""outcome":"refused""#), "{refused}");
    }
}
