//! Lines of the fixtures (`tests/fixtures/*.jsonl`, written in the format of `codex exec
//! --json`) into what they say.

use super::*;
use serde_json::json;

/// A fixture's text.
pub(crate) fn fixture(name: &str) -> &'static str {
    match name {
        "text" => include_str!("../tests/fixtures/text.jsonl"),
        "tools" => include_str!("../tests/fixtures/tools.jsonl"),
        "usage_limit" => include_str!("../tests/fixtures/usage_limit.jsonl"),
        "resumed" => include_str!("../tests/fixtures/resumed.jsonl"),
        "own_tools" => include_str!("../tests/fixtures/own_tools.jsonl"),
        _ => panic!("no fixture {name}"),
    }
}

/// What each line of fixture `name` says, the lines to skip left out.
pub(crate) fn parsed(name: &str) -> Vec<Parsed> {
    let parser = Parser::new(vec!["files__read".into(), "git__status".into()], "s1-");
    fixture(name)
        .lines()
        .filter_map(|l| parser.line(l))
        .collect()
}

#[test]
fn a_text_answer_starts_the_thread_reasons_answers_and_counts_its_tokens() {
    assert_eq!(
        parsed("text"),
        [
            Parsed::Started {
                thread_id: "0199a213-81c0-7800-8aa1-bbab2a035a53".into()
            },
            Parsed::Thinking("**Greeting the person**".into()),
            Parsed::Text("Hello! How can I help?".into()),
            Parsed::Done(Usage {
                input_tokens: 315,
                output_tokens: 122,
                cache_read_tokens: 24448,
                cache_write_tokens: 0,
            }),
        ]
    );
}

#[test]
fn papotes_calls_and_their_results_carry_the_runs_ids() {
    let lines = parsed("tools");
    assert_eq!(lines.len(), 8, "the note and the todo list are skipped");
    assert_eq!(
        lines[2],
        Parsed::ToolUse {
            id: "s1-item_1".into(),
            name: "files__read".into(),
            input: json!({"path": "README.md"}),
        }
    );
    assert_eq!(
        lines[3],
        Parsed::ToolResult {
            id: "s1-item_1".into(),
            content: "# Papote".into(),
            is_error: false,
        }
    );
    assert_eq!(
        lines[5],
        Parsed::ToolResult {
            id: "s1-item_3".into(),
            content: "tool call error: the server went away".into(),
            is_error: true,
        }
    );
    assert_eq!(
        lines[7],
        Parsed::Done(Usage {
            input_tokens: 800,
            output_tokens: 50,
            cache_read_tokens: 200,
            cache_write_tokens: 0,
        })
    );
}

#[test]
fn a_usage_limit_is_a_rate_limit_after_the_stream_errors() {
    let lines = parsed("usage_limit");
    assert_eq!(
        lines[1],
        Parsed::StreamError("stream disconnected before completion; retrying 1/5".into())
    );
    let Parsed::Failed(e, usage) = &lines[2] else {
        panic!("{:?}", lines[2]);
    };
    assert_eq!(e.kind, ProviderErrorKind::RateLimit);
    assert!(
        e.message
            .starts_with("Codex CLI: You've hit your usage limit")
    );
    assert_eq!(*usage, Usage::default(), "no counts given, none made up");
}

#[test]
fn a_failed_turn_keeps_the_counts_the_cli_reported() {
    let line = r#"{"type":"turn.failed","error":{"message":"boom"},"usage":{"input_tokens":120,"cached_input_tokens":20,"output_tokens":7}}"#;
    let Some(Parsed::Failed(_, usage)) = Parser::default().line(line) else {
        panic!("a failure");
    };
    assert_eq!(
        usage,
        Usage {
            input_tokens: 100,
            output_tokens: 7,
            cache_read_tokens: 20,
            cache_write_tokens: 0,
        }
    );
}

#[test]
fn the_clis_own_tools_and_warnings_are_told_to_the_person() {
    let lines = parsed("own_tools");
    assert_eq!(
        lines[1..4],
        [
            Parsed::Notice("Codex CLI ran a command of its own: bash -lc ls".into()),
            Parsed::Notice("Codex CLI changed files on its own: a.txt, b.txt".into()),
            Parsed::Notice("Codex CLI: model metadata not found; defaults used".into()),
        ]
    );
}

#[test]
fn a_qualified_or_foreign_tool_name_is_brought_back_or_kept_apart() {
    let parser = Parser::new(vec!["files__read".into()], "p-");
    let call = |server: &str, tool: &str| {
        let line = json!({"type": "item.started", "item": {"id": "item_0",
            "type": "mcp_tool_call", "server": server, "tool": tool}});
        match parser.line(&line.to_string()) {
            Some(Parsed::ToolUse { name, input, .. }) => {
                assert_eq!(input, Value::Null, "no arguments reported");
                name
            }
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(call("papote", "mcp__papote__files__read"), "files__read");
    assert_eq!(call("papote", "files__read"), "files__read");
    assert_eq!(call("github", "search"), "github__search");
}

#[test]
fn failures_are_classified_by_their_words() {
    let kind = |m: &str| classify(m).kind;
    assert_eq!(kind("429 Too Many Requests"), ProviderErrorKind::RateLimit);
    assert_eq!(
        kind("401 Unauthorized: token expired"),
        ProviderErrorKind::Authentication
    );
    assert_eq!(
        kind("context_length_exceeded"),
        ProviderErrorKind::ContextFull
    );
    assert_eq!(
        kind("stream disconnected before completion"),
        ProviderErrorKind::Unavailable
    );
    assert_eq!(kind("something odd"), ProviderErrorKind::Other);
}

#[test]
fn lines_that_are_not_events_are_skipped() {
    let parser = Parser::default();
    for line in [
        "",
        "not json",
        "{}",
        r#"{"type":"turn.started"}"#,
        r#"{"type":"x.new"}"#,
    ] {
        assert_eq!(parser.line(line), None, "{line}");
    }
}
