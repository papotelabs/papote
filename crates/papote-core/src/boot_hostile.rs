//! Hostile start-up output: stray prints, cut lines, spoofing text, floods. Each must end the
//! start as a failure; none may be read as a port, a step or a log line.

use super::*;

fn started() -> Sequence {
    let mut s = Sequence::new(1);
    s.feed(r#"{"event":"boot","api":1}"#).unwrap();
    s
}

#[test]
fn stray_output_is_refused() {
    for line in [
        "",
        "\n",
        "thread 'main' panicked at src/main.rs",
        "Compiling papote-server v0.1.0",
        "[]",
        "null",
        "\"ready\"",
        "{}",
        r#"{"event":"ready","port":4321}"#,
        r#"{"event":"started","port":4321,"api":1}"#,
        r#"{"event":"ready","port":"4321","api":1}"#,
        r#"{"event":"ready","port":4321,"api":1,"token":"x"}"#,
        r#"{"event":"ready","port":43"#,
        r#"{"event":"step","step":"plugins","extra":1}"#,
        r#"{"event":"step","step":"compile"}"#,
        r#"{"event":"log"}"#,
        r#"{"event":"log","text":7}"#,
        r#"{"event":"failed","kind":"meltdown","reason":"x"}"#,
        r#"{"event":"progress","done":1.5,"total":2}"#,
        r#"{"event":"progress","done":-1,"total":2}"#,
        r#"{"event":"log","text":"a"} {"event":"log","text":"b"}"#,
    ] {
        assert!(started().feed(line).is_err(), "accepted {line:?}");
    }
}

#[test]
fn text_that_could_spoof_a_line_is_refused() {
    for text in [
        "a\nb",
        "a\rb",
        "a\u{1b}[31mred",
        "\u{202E}gol.exe",
        "a\u{2066}b",
        "",
        "   ",
        "\u{0}",
    ] {
        let line = serde_json::json!({ "event": "log", "text": text }).to_string();
        assert_eq!(
            started().feed(&line),
            Err(SequenceError::Line(LineError::BadText)),
            "{text:?}"
        );
        let failed = serde_json::json!({ "event": "failed", "kind": "other", "reason": text });
        assert!(started().feed(&failed.to_string()).is_err(), "{text:?}");
    }
    let long = serde_json::json!({ "event": "waiting", "text": "x".repeat(MAX_TEXT + 1) });
    assert_eq!(
        started().feed(&long.to_string()),
        Err(SequenceError::Line(LineError::BadText))
    );
}

#[test]
fn whatever_the_writer_is_given_reads_back() {
    for text in [
        "a\nb",
        "\u{202E}gol.exe",
        "",
        "\u{1b}[2J",
        &"é".repeat(MAX_TEXT * 2),
    ] {
        let line = BootLine::Log { text: text.into() }.to_line();
        assert!(
            matches!(started().feed(&line), Ok(Next::Line(BootLine::Log { .. }))),
            "{line}"
        );
        let failed = BootLine::Failed {
            kind: FailureKind::Other,
            reason: text.into(),
        }
        .to_line();
        assert!(matches!(started().feed(&failed), Ok(Next::Failed { .. })));
    }
}

#[test]
fn progress_must_add_up() {
    for (done, total) in [(3, 2), (1, MAX_TOTAL + 1)] {
        let line = BootLine::Progress { done, total }.to_line();
        assert_eq!(
            started().feed(&line),
            Err(SequenceError::Line(LineError::BadProgress))
        );
    }
}

#[test]
fn an_overlong_line_is_refused() {
    let padding = " ".repeat(MAX_LINE as usize);
    let line = format!("{padding}{{\"event\":\"ready\",\"port\":80,\"api\":1}}");
    assert_eq!(
        Sequence::new(1).feed(&line),
        Err(SequenceError::Line(LineError::TooLong))
    );
}

#[test]
fn a_flood_of_lines_ends_the_start() {
    let mut s = started();
    let line = BootLine::Progress { done: 0, total: 1 }.to_line();
    for _ in 1..MAX_LINES {
        s.feed(&line).unwrap();
    }
    assert_eq!(s.feed(&line), Err(SequenceError::TooMany));
}
