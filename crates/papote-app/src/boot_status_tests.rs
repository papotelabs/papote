//! The boot status as the server's lines and the supervision loop change it.

use super::*;
use std::sync::{Arc, Mutex};

/// A tracker whose events and log lines land in the returned lists.
type Seen = (
    Tracker,
    Arc<Mutex<Vec<BootStatus>>>,
    Arc<Mutex<Vec<BootLogLine>>>,
);

fn tracker() -> Seen {
    let statuses = Arc::new(Mutex::new(Vec::new()));
    let lines = Arc::new(Mutex::new(Vec::new()));
    let (s, l) = (statuses.clone(), lines.clone());
    let t = Tracker::new(
        Box::new(move |st| s.lock().unwrap().push(st.clone())),
        Box::new(move |line| l.lock().unwrap().push(line.clone())),
        || 1_700_000_000_000,
        Some("papote.log".into()),
    );
    (t, statuses, lines)
}

fn step(s: BootStep) -> BootLine {
    BootLine::Step { step: s }
}

#[tokio::test(start_paused = true)]
async fn follows_the_steps_with_their_elapsed_time() {
    let (t, statuses, lines) = tracker();
    t.attempt_begins();
    t.server_line(&step(BootStep::Server));
    t.server_line(&BootLine::Log {
        text: "listening on 127.0.0.1:4317".into(),
    });
    t.server_line(&step(BootStep::Plugins));
    t.server_line(&BootLine::Progress {
        done: 14,
        total: 17,
    });
    t.server_line(&BootLine::Waiting {
        text: "calendar 1.2.0".into(),
    });
    tokio::time::advance(Duration::from_secs(18)).await;

    let st = t.status();
    assert_eq!(st.attempt, 1);
    assert_eq!(st.phase, BootPhase::Starting);
    assert_eq!(st.step, Some(BootStep::Plugins));
    assert_eq!(st.step_elapsed_ms, Some(18_000));
    assert_eq!(
        st.progress,
        Some(BootProgress {
            done: 14,
            total: 17
        })
    );
    assert_eq!(
        st.waiting,
        Some(BootWaiting {
            text: "calendar 1.2.0".into(),
            elapsed_ms: 18_000
        })
    );
    assert_eq!(st.log_file.as_deref(), Some("papote.log"));
    let sources: Vec<_> = st.log.iter().map(|l| (l.source, l.text.as_str())).collect();
    assert_eq!(
        sources,
        [
            (LogSource::App, "starting papote-server"),
            (LogSource::Server, "listening on 127.0.0.1:4317"),
        ]
    );
    assert_eq!(lines.lock().unwrap().len(), 2);
    // One event per change, in order.
    let seqs: Vec<u64> = statuses.lock().unwrap().iter().map(|s| s.seq).collect();
    assert_eq!(seqs, [1, 2, 3, 4, 5, 6]);
    assert_eq!(st.seq, 7);
}

#[tokio::test(start_paused = true)]
async fn a_new_step_clears_the_count_and_the_wait() {
    let (t, _, _) = tracker();
    t.attempt_begins();
    t.server_line(&step(BootStep::Plugins));
    t.server_line(&BootLine::Progress { done: 1, total: 2 });
    t.server_line(&BootLine::Waiting { text: "x".into() });
    t.server_line(&step(BootStep::Workspace));
    let st = t.status();
    assert_eq!(st.step, Some(BootStep::Workspace));
    assert_eq!(st.progress, None);
    assert_eq!(st.waiting, None);
    // A log line under a step is tagged with it, and ends the wait.
    t.server_line(&BootLine::Waiting { text: "y".into() });
    t.server_line(&BootLine::Log {
        text: "1 deleted conversation(s) purged".into(),
    });
    let st = t.status();
    assert_eq!(st.waiting, None);
    assert_eq!(st.log.last().unwrap().source, LogSource::Workspace);
}

#[tokio::test(start_paused = true)]
async fn restart_give_up_and_retry_keep_the_log() {
    let (t, _, lines) = tracker();
    t.attempt_begins();
    let crash = BootFailure::new(
        FailureKind::Crashed,
        "the server stopped while starting (exit code: 101).",
    );
    t.restarting(&crash, Duration::from_millis(250));
    t.attempt_begins();
    let busy = BootFailure::new(
        FailureKind::PortInUse,
        "port 4317 is already used by another program.",
    );
    t.gave_up(&busy);
    let st = t.status();
    assert_eq!(
        st.phase,
        BootPhase::Failed {
            failure: busy.clone()
        }
    );
    assert_eq!(st.attempt, 2);
    assert_eq!(st.step, None);
    let texts: Vec<_> = st.log.iter().map(|l| (l.level, l.text.as_str())).collect();
    assert_eq!(
        texts,
        [
            (LogLevel::Info, "starting papote-server"),
            (
                LogLevel::Warn,
                "the server stopped while starting (exit code: 101). Starting again in 250 ms."
            ),
            (LogLevel::Info, "starting papote-server (attempt 2)"),
            (
                LogLevel::Warn,
                "Papote couldn't start: port 4317 is already used by another program."
            ),
        ]
    );
    assert_eq!(lines.lock().unwrap().len(), 4);
    t.attempt_begins();
    t.ready();
    let st = t.status();
    assert_eq!((st.phase, st.attempt), (BootPhase::Ready, 3));
}

#[test]
fn remembers_a_ready_server_through_a_crash_and_a_give_up() {
    let (t, _, _) = tracker();
    let crash = BootFailure::new(FailureKind::Crashed, "the server stopped (exit code: 1).");
    t.attempt_begins();
    t.restarting(&crash, Duration::from_millis(250));
    t.attempt_begins();
    t.gave_up(&crash);
    assert!(
        !t.has_been_ready(),
        "never ready: the boot screen is still up"
    );
    t.attempt_begins();
    t.ready();
    t.restarting(&crash, Duration::from_millis(250));
    t.attempt_begins();
    t.gave_up(&crash);
    assert!(t.has_been_ready(), "ready once: the shell has taken over");
}

#[test]
fn the_log_keeps_the_last_lines_only() {
    let (t, _, lines) = tracker();
    t.attempt_begins();
    t.server_line(&step(BootStep::Plugins));
    for i in 0..(MAX_LOG + 20) {
        t.server_line(&BootLine::Log {
            text: format!("line {i}"),
        });
    }
    let st = t.status();
    assert_eq!(st.log.len(), MAX_LOG);
    assert_eq!(
        st.log.last().unwrap().text,
        format!("line {}", MAX_LOG + 19)
    );
    // The file is given every line.
    assert_eq!(lines.lock().unwrap().len(), MAX_LOG + 21);
}

#[test]
fn serializes_in_the_shape_the_shell_reads() {
    let (t, _, _) = tracker();
    t.gave_up(&BootFailure::new(FailureKind::ApiMismatch, "x."));
    let json = serde_json::to_value(t.status()).unwrap();
    assert_eq!(
        json["phase"],
        serde_json::json!({ "kind": "failed", "failure": { "kind": "api-mismatch", "reason": "x." } })
    );
    assert_eq!(json["log"][0]["source"], "app");
    assert_eq!(json["log"][0]["level"], "warn");
    assert_eq!(json["log"][0]["atMs"], 1_700_000_000_000u64);
    assert!(json["stepElapsedMs"].is_null());
    assert_eq!(json["logFile"], "papote.log");
}
