//! The start-up lines as the server writes them and the app reads them.

use super::*;

fn seq() -> Sequence {
    Sequence::new(1)
}

#[test]
fn a_whole_start_reads_through() {
    let mut s = seq();
    let lines = [
        BootLine::Boot { api: 1 },
        BootLine::Step {
            step: BootStep::Server,
        },
        BootLine::Log {
            text: "listening on 127.0.0.1:4317".into(),
        },
        BootLine::Step {
            step: BootStep::Plugins,
        },
        BootLine::Progress { done: 0, total: 17 },
        BootLine::Waiting {
            text: "calendar 1.2.0".into(),
        },
        BootLine::Progress { done: 1, total: 17 },
        BootLine::Step {
            step: BootStep::Workspace,
        },
    ];
    for line in lines {
        assert_eq!(
            s.feed(&format!("{}\n", line.to_line())),
            Ok(Next::Line(line))
        );
    }
    let ready = BootLine::Ready { port: 4317, api: 1 }.to_line();
    assert_eq!(ready, r#"{"event":"ready","port":4317,"api":1}"#);
    assert_eq!(s.feed(&ready), Ok(Next::Ready(4317)));
}

#[test]
fn the_ready_line_alone_still_works() {
    assert_eq!(
        seq().feed("{\"api\":1,\"port\":65535,\"event\":\"ready\"}\r\n"),
        Ok(Next::Ready(65535))
    );
}

#[test]
fn a_failure_ends_the_sequence_with_its_reason() {
    let mut s = seq();
    s.feed(r#"{"event":"boot","api":1}"#).unwrap();
    let failed = BootLine::Failed {
        kind: FailureKind::PortInUse,
        reason: "port 4317 is already used by another program.".into(),
    };
    assert_eq!(
        failed.to_line(),
        r#"{"event":"failed","kind":"port-in-use","reason":"port 4317 is already used by another program."}"#
    );
    assert_eq!(
        s.feed(&failed.to_line()),
        Ok(Next::Failed {
            kind: FailureKind::PortInUse,
            reason: "port 4317 is already used by another program.".into()
        })
    );
}

#[test]
fn the_api_is_checked_on_the_first_line() {
    assert_eq!(
        seq().feed(r#"{"event":"boot","api":2}"#),
        Err(SequenceError::WrongApi {
            found: 2,
            expected: 1
        })
    );
    assert_eq!(
        seq().feed(r#"{"event":"ready","port":80,"api":2}"#),
        Err(SequenceError::WrongApi {
            found: 2,
            expected: 1
        })
    );
}

#[test]
fn lines_need_the_first_line_before_them() {
    assert_eq!(
        seq().feed(r#"{"event":"step","step":"server"}"#),
        Err(SequenceError::NotStarted)
    );
    assert_eq!(
        seq().feed(r#"{"event":"failed","kind":"other","reason":"x"}"#),
        Err(SequenceError::NotStarted)
    );
    let mut s = seq();
    s.feed(r#"{"event":"boot","api":1}"#).unwrap();
    assert_eq!(
        s.feed(r#"{"event":"boot","api":1}"#),
        Err(SequenceError::StartedTwice)
    );
}

#[test]
fn a_bad_port_is_refused() {
    for port in ["0", "65536"] {
        let line = format!("{{\"event\":\"ready\",\"port\":{port},\"api\":1}}");
        assert_eq!(seq().feed(&line), Err(SequenceError::BadPort), "{line}");
    }
    assert!(
        seq()
            .feed(r#"{"event":"ready","port":-1,"api":1}"#)
            .is_err()
    );
}

#[test]
fn clean_text_makes_one_printable_line() {
    assert_eq!(clean_text("  a\r\n\tb  \u{202E}c "), "a b c");
    assert_eq!(clean_text("\n\u{0}"), "?");
    let long = "x".repeat(MAX_TEXT + 10);
    let cut = clean_text(&long);
    assert_eq!(cut.chars().count(), MAX_TEXT);
    assert!(cut.ends_with('…'));
    let exact = "y".repeat(MAX_TEXT);
    assert_eq!(clean_text(&exact), exact);
}

#[test]
fn permanent_failures_are_those_a_restart_cannot_fix() {
    assert!(FailureKind::PortInUse.permanent());
    assert!(FailureKind::ApiMismatch.permanent());
    assert!(FailureKind::MissingServer.permanent());
    assert!(FailureKind::MissingComponent.permanent());
    assert!(!FailureKind::Crashed.permanent());
    assert!(!FailureKind::TimedOut.permanent());
    assert!(!FailureKind::Other.permanent());
}
