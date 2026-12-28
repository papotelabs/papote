//! The steps read from the stream fixtures, with Papote's calls arriving where the CLI makes
//! them: after the model's answer is whole, before the CLI's result line for them.

use super::*;
use crate::parse::tests::{QUOTA, TEXT, TOOLS, parse_all};
use papote_core::ids::ToolCallId;
use papote_core::provider::{ProviderError, ProviderErrorKind};

/// A short name for each output, to compare whole runs.
fn name(out: &Out) -> String {
    match out {
        Out::Event(SegmentEvent::Started { session_id, model }) => {
            format!("started {} {model}", &session_id[..8])
        }
        Out::Event(SegmentEvent::StepStarted) => "step".into(),
        Out::Event(SegmentEvent::StepEnded) => "end".into(),
        Out::Event(SegmentEvent::Model(ProviderEvent::TextDelta(t))) => format!("text {t}"),
        Out::Event(SegmentEvent::Model(ProviderEvent::ToolCall { name, .. })) => {
            format!("call {name}")
        }
        Out::Event(SegmentEvent::Model(ProviderEvent::Usage(u))) => {
            format!("usage {}+{}", u.input_tokens, u.output_tokens)
        }
        Out::Event(SegmentEvent::ToolResult { call_id, .. }) => format!("own result {}", call_id.0),
        Out::Event(SegmentEvent::Notice(t)) => format!("notice {t}"),
        Out::Event(SegmentEvent::Finished) => "finished".into(),
        Out::Event(other) => format!("{other:?}"),
        Out::Fail(e) => format!("fail {:?}", e.kind),
    }
}

/// Runs `fixture` through the steps; each call of `served` reaches Papote right after the
/// CLI's last `tool_use` before its result.
fn run(fixture: &str, served: &[&str]) -> Vec<String> {
    let mut steps = Steps::default();
    let mut out = Vec::new();
    let mut pending: Vec<&str> = Vec::new();
    for parsed in parse_all(fixture) {
        if matches!(parsed, Parsed::ToolResult { .. }) {
            for id in pending.drain(..) {
                out.extend(steps.before_request(&ToolCallId(id.into())));
                // Stands for the request the segment hands the engine.
                out.push(Out::Event(SegmentEvent::Notice(format!("request {id}"))));
            }
        }
        if let Parsed::ToolUse { id, .. } = &parsed
            && let Some(id) = served.iter().find(|s| **s == id)
        {
            pending.push(id);
        }
        out.extend(steps.on_parsed(parsed));
    }
    out.iter().map(name).collect()
}

#[test]
fn a_text_answer_is_one_step_with_the_runs_usage_at_the_end() {
    assert_eq!(
        run(TEXT, &[]),
        [
            "started 6f1c2a52 gemini-2.5-pro",
            "step",
            "text Hello",
            "text  there.",
            "usage 400+50",
            "finished",
        ]
    );
}

#[test]
fn a_step_ends_before_papote_serves_its_calls_and_their_cli_results_are_dropped() {
    let a = "files__read-1765965661100-a1";
    let b = "git__status-1765965661110-b2";
    assert_eq!(
        run(TOOLS, &[a, b]),
        [
            "started 0d9e7f3a gemini-3-pro-preview",
            "step",
            "text Reading it.",
            "call files__read",
            "call git__status",
            "end",
            "notice request files__read-1765965661100-a1",
            "notice request git__status-1765965661110-b2",
            // The CLI's own results for the served calls are not passed on.
            "step",
            "call run_shell_command",
            "end",
            // A call that never reached Papote keeps the CLI's result.
            "own result run_shell_command-1765965662000-c3",
            "step",
            "text It says: a desktop app.",
            "usage 8800+300",
            "finished",
        ]
    );
}

#[test]
fn a_failure_after_a_warning_fails_the_segment() {
    assert_eq!(
        run(QUOTA, &[]),
        [
            "started 9a8b7c6d gemini-2.5-pro",
            "notice Gemini CLI warning: Retrying after a 429 from the API.",
            "fail RateLimit",
        ]
    );
}

#[test]
fn a_failure_that_spent_tokens_gives_them_in_a_step_first() {
    let mut steps = Steps::default();
    let error = ProviderError::new(ProviderErrorKind::Other, "x");
    let usage = Usage {
        input_tokens: 10,
        output_tokens: 2,
        ..Usage::default()
    };
    let out: Vec<String> = steps
        .on_parsed(Parsed::Failed(error, usage))
        .iter()
        .map(name)
        .collect();
    assert_eq!(out, ["step", "usage 10+2", "end", "fail Other"]);
    assert!(steps.over);
}
