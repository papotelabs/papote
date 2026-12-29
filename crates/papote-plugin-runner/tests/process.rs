//! `papote:plugin/process` end to end: the runner binary with the test component, which
//! streams a program's output, writes its input, keeps a long-running program and kills it,
//! and loses its programs with its instance when it traps. Each kill takes the whole tree and
//! the run's home and temporary folders. A start sweeps the folders a crashed runner left.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Lab, Runner, is_error, text};
use papote_core::permission_items::Item;
use papote_core::plugin::live_grant::{GRANT_UPDATE, LiveGrant};
use papote_core::plugin::sandbox::GrantedProgram;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The platform shell, granted as `sh`.
fn shell() -> GrantedProgram {
    let path = if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        PathBuf::from(format!(r"{root}\System32\cmd.exe"))
    } else {
        PathBuf::from("/bin/sh")
    };
    GrantedProgram::new("sh", Some(path))
}

/// The shell's arguments for `script`, written once per OS.
fn script(windows: &[&str], unix: &str) -> Value {
    if cfg!(windows) {
        let mut words = vec!["/D", "/C"];
        words.extend(windows);
        json!(words)
    } else {
        json!(["-c", unix])
    }
}

/// The run folders left in the plugin's `${data}`.
fn runs_left(lab: &Lab) -> usize {
    std::fs::read_dir(lab.path("data/.papote-runs"))
        .map(|d| d.count())
        .unwrap_or(0)
}

async fn runner(lab: &Lab) -> Runner {
    let mut config = lab.config();
    config.programs = vec![shell()];
    Runner::start(&config).await
}

/// A program that prints `started`, then lives two minutes in a child that holds its output.
fn long_lived() -> Value {
    script(
        &["echo", "started", "&", "ping", "-n", "120", "127.0.0.1"],
        "echo started; sleep 120; echo never",
    )
}

#[tokio::test]
async fn output_streams_and_input_is_written() {
    let lab = Lab::new();
    let mut r = runner(&lab).await;

    let streamed = r
        .tool(
            "stream",
            json!({ "program": "sh", "args": script(
                &["echo", "one", "&", "ping", "-n", "3", "127.0.0.1", ">nul", "&", "echo", "two"],
                "echo one; sleep 2; echo two",
            ) }),
        )
        .await;
    let said = text(&streamed).to_owned();
    let parts: Vec<&str> = said.splitn(4, '|').collect();
    assert_eq!(parts.len(), 4, "{streamed}; log: {}", r.log());
    let chunks: u32 = parts[0].parse().unwrap();
    assert!(chunks >= 2, "read in pieces as it printed: {said}");
    assert_eq!(parts[1], "true", "its first line came while it ran: {said}");
    assert_eq!(parts[2], "Some(0)", "{said}");
    let lines: Vec<&str> = parts[3].lines().map(str::trim).collect();
    assert_eq!(lines, ["one", "two"], "{said}");

    let echoed = r
        .tool(
            "stream",
            json!({
                "program": "sh",
                "args": script(
                    &["set", "/p", "LINE=", "&", "call", "echo", "got:%LINE%"],
                    "read LINE; echo got:$LINE",
                ),
                "stdin": "hello\n",
            }),
        )
        .await;
    assert!(
        text(&echoed).trim_end().ends_with("|Some(0)|got:hello"),
        "{echoed}"
    );

    // Run to completion is the same API underneath.
    let ran = r
        .tool(
            "run",
            json!({ "program": "sh", "args": script(&["echo", "done"], "echo done"), "env": { "MODE": "literal value" } }),
        )
        .await;
    assert_eq!(text(&ran).trim(), "Some(0)|done", "{ran}");
    assert_eq!(runs_left(&lab), 0);
    r.stop().await;
}

#[tokio::test]
async fn a_long_running_program_is_killed_with_its_tree_and_folders() {
    let lab = Lab::new();
    let mut r = runner(&lab).await;
    let started = r
        .tool(
            "start",
            json!({ "program": "sh", "args": long_lived(), "timeout_ms": 600_000 }),
        )
        .await;
    assert!(
        text(&started).contains("started"),
        "{started}; log: {}",
        r.log()
    );
    assert_eq!(runs_left(&lab), 1, "its home and temporary folders");

    let begun = Instant::now();
    let killed = r.tool("kill", json!({})).await;
    assert!(!is_error(&killed), "{killed}");
    // No exit code, killed by the plugin, and nothing more printed: its output ended, so the
    // child holding it is gone too.
    assert_eq!(text(&killed).trim(), "None|true|", "{killed}");
    assert!(
        begun.elapsed() < Duration::from_secs(15),
        "{:?}",
        begun.elapsed()
    );
    assert_eq!(runs_left(&lab), 0, "its folders are removed by the kill");

    let ends: Vec<&Value> = r
        .notifications
        .iter()
        .filter(|n| n["method"] == "activity" && n["params"]["interface"] == "process")
        .collect();
    assert_eq!(ends.len(), 2, "{ends:#?}");
    assert_eq!(ends[0]["params"]["reason"], "started");
    assert!(
        ends[1]["params"]["reason"]
            .as_str()
            .unwrap()
            .contains("killed by the plugin"),
        "{ends:#?}"
    );
    r.stop().await;
}

#[tokio::test]
async fn a_trapped_component_loses_its_programs() {
    let lab = Lab::new();
    let mut r = runner(&lab).await;
    let started = r
        .tool(
            "start",
            json!({ "program": "sh", "args": long_lived(), "timeout_ms": 600_000 }),
        )
        .await;
    assert!(
        text(&started).contains("started"),
        "{started}; log: {}",
        r.log()
    );
    assert_eq!(runs_left(&lab), 1);

    // The trap ends the instance; its children go with its store, and each is killed.
    let trapped = r.tool("trap", json!({})).await;
    assert_eq!(trapped["error"]["code"], -32005, "{trapped}");
    let begun = Instant::now();
    while runs_left(&lab) > 0 {
        assert!(
            begun.elapsed() < Duration::from_secs(20),
            "the run's folders stay"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // The new instance has none to kill.
    let none = r.tool("kill", json!({})).await;
    assert_eq!(text(&none), "nothing started", "{none}");
    r.stop().await;
}

/// Asks the component `tool` (`program_status` or the older `program_state`) about each program
/// of `cases`, and checks the answer's case.
async fn states(r: &mut Runner, tool: &str, cases: &[(&str, &str)]) {
    let kind = if tool == "program_status" {
        "ProgramStatus"
    } else {
        "ProgramState"
    };
    for (program, state) in cases {
        let said = r.tool(tool, json!({ "program": program })).await;
        let expected = format!("{kind}::{state}");
        assert_eq!(text(&said), expected, "{tool} {program}; log: {}", r.log());
    }
}

/// `process.program-status-of` through the component: each of the four states at start and
/// after a `grant.update`, asked during a tool call (when the core can be asked for a grant)
/// without one `grant.ask` or one report; the older `program-state-of` reads a blocked program as
/// not granted. A run of a program not granted still asks and is still reported as refused.
#[tokio::test]
async fn a_programs_state_is_read_without_asking_or_reporting() {
    let lab = Lab::new();
    let mut config = lab.config();
    config.programs = vec![
        shell(),
        GrantedProgram::new("gone", None),
        GrantedProgram::new("moved", Some(lab.path("no-such-program"))).optional(),
        GrantedProgram::new("semgrep", None).optional(),
    ];
    config.blocked_programs = vec![Item::parse("program:trivy").unwrap()];
    let mut r = Runner::start(&config).await;
    let activities = |r: &Runner| -> Vec<Value> {
        let all = r.notifications.iter();
        all.filter(|n| n["method"] == "activity").cloned().collect()
    };

    let (ready, missing, blocked, not_granted) = ("Ready", "Missing", "Blocked", "NotGranted");
    let mut cases = vec![("sh", ready), ("gone", missing), ("moved", missing)];
    cases.extend([
        ("semgrep", missing),
        ("trivy", blocked),
        ("gemini", not_granted),
    ]);
    states(&mut r, "program_status", &cases).await;
    let older = [("sh", ready), ("semgrep", missing), ("trivy", not_granted)];
    states(&mut r, "program_state", &older).await;

    // The person unblocks and grants `trivy` (not found), blocks `sem*` and removes `sh`.
    let live = LiveGrant {
        programs: vec![GrantedProgram::new("trivy", None).optional()],
        blocked_programs: vec![Item::parse("program:sem*").unwrap()],
        ..LiveGrant::default()
    };
    let update = json!({ "jsonrpc": "2.0", "method": GRANT_UPDATE, "params": live });
    r.send_raw(&update.to_string()).await;
    let after = [
        ("trivy", missing),
        ("semgrep", blocked),
        ("sh", not_granted),
    ];
    states(&mut r, "program_status", &after).await;
    assert!(r.grant_asks.is_empty(), "{:?}", r.grant_asks);
    assert!(activities(&r).is_empty(), "{:?}", activities(&r));
    assert_eq!(runs_left(&lab), 0);

    let refused = r.tool("run", json!({ "program": "gemini" })).await;
    assert!(text(&refused).contains("NotGranted"), "{refused}");
    assert_eq!(r.grant_asks, ["program:gemini"]);
    let reported = activities(&r);
    assert_eq!(reported.len(), 1, "{reported:?}");
    assert_eq!(reported[0]["params"]["notGranted"], true, "{reported:?}");
    r.stop().await;
}

/// The id of a shell that ran and ended: no process has it now, as a crashed runner's.
async fn dead_pid() -> u32 {
    let path = shell().path.unwrap();
    let args = if cfg!(windows) {
        vec!["/D", "/C", "exit 0"]
    } else {
        vec!["-c", "exit 0"]
    };
    let spec = papote_process::Spec::new(path)
        .args(args)
        .stdin(papote_process::Io::Null)
        .stdout(papote_process::Io::Null)
        .stderr(papote_process::Io::Null);
    let mut child = papote_process::spawn(&spec).unwrap();
    let pid = child.id().unwrap();
    child.wait().await.unwrap();
    pid
}

#[tokio::test]
async fn a_start_sweeps_a_crashed_runners_folders_and_spares_live_runs() {
    let lab = Lab::new();
    // A runner already at work on the same data folder, its run under way.
    let mut first = runner(&lab).await;
    let started = first
        .tool(
            "start",
            json!({ "program": "sh", "args": long_lived(), "timeout_ms": 600_000 }),
        )
        .await;
    assert!(text(&started).contains("started"), "{started}");
    assert_eq!(runs_left(&lab), 1);
    // What a crashed runner left, and a folder of another live process (this test).
    let runs = lab.path("data/.papote-runs");
    let stale = runs.join(format!("{}-0", dead_pid().await));
    let other = runs.join(format!("{}-0", std::process::id()));
    for folder in [&stale, &other] {
        std::fs::create_dir_all(folder.join("home")).unwrap();
        std::fs::write(folder.join("home").join("left.txt"), b"x").unwrap();
    }

    let second = runner(&lab).await;
    let begun = Instant::now();
    while stale.exists() {
        assert!(
            begun.elapsed() < Duration::from_secs(20),
            "the crashed runner's folder stays; log: {}",
            second.log()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(other.join("home").join("left.txt").exists());
    assert_eq!(
        runs_left(&lab),
        2,
        "the first runner's run and the live process's"
    );

    let killed = first.tool("kill", json!({})).await;
    assert!(!is_error(&killed), "{killed}");
    second.stop().await;
    first.stop().await;
}
