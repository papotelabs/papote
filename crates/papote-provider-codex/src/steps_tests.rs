//! The fixtures replayed through [`Steps`]: the events the engine reads, a call served by
//! Papote right after the stream announced it.

use super::*;
use crate::parse::tests::parsed;
use papote_core::ids::ToolCallId;
use papote_core::provider::{ProviderError, ProviderErrorKind};

/// One output, in a few words.
fn said(out: &Out) -> String {
    match out {
        Out::Fail(e) => format!("fail {:?}", e.kind),
        Out::Event(event) => match event {
            SegmentEvent::Started { session_id, model } => format!("started {session_id} {model}"),
            SegmentEvent::StepStarted => "step".into(),
            SegmentEvent::StepEnded => "end".into(),
            SegmentEvent::Model(ProviderEvent::TextDelta(t)) => format!("text {t}"),
            SegmentEvent::Model(ProviderEvent::ThinkingDelta(t)) => format!("thinking {t}"),
            SegmentEvent::Model(ProviderEvent::ToolCall { id, name, .. }) => {
                format!("call {id} {name}")
            }
            SegmentEvent::Model(ProviderEvent::Usage(u)) => format!(
                "usage {} {} {}",
                u.input_tokens, u.output_tokens, u.cache_read_tokens
            ),
            SegmentEvent::ToolResult {
                call_id, is_error, ..
            } => format!("result {} {is_error}", call_id.0),
            SegmentEvent::Notice(t) => format!("notice {t}"),
            SegmentEvent::SessionLost => "lost".into(),
            SegmentEvent::Finished => "finished".into(),
            other => format!("{other:?}"),
        },
    }
}

/// Replays fixture `name` on `steps`; Papote serves each call of `served` once announced.
fn replay(name: &str, mut steps: Steps, served: &[&str]) -> Vec<String> {
    let mut outs = Vec::new();
    for line in parsed(name) {
        let call = match &line {
            Parsed::ToolUse { id, .. } if served.contains(&id.as_str()) => Some(id.clone()),
            _ => None,
        };
        outs.extend(steps.on_parsed(line).iter().map(said));
        if let Some(id) = call {
            outs.extend(
                steps
                    .before_request(&ToolCallId(id.clone()))
                    .iter()
                    .map(said),
            );
            outs.push(format!("request {id}"));
        }
    }
    outs
}

const THREAD: &str = "0199a213-81c0-7800-8aa1-bbab2a035a53";

#[test]
fn a_text_answer_is_one_step_carrying_the_runs_usage() {
    assert_eq!(
        replay("text", Steps::new("default", None), &[]),
        [
            format!("started {THREAD} default"),
            "step".into(),
            "thinking **Greeting the person**".into(),
            "text Hello! How can I help?".into(),
            "usage 315 122 24448".into(),
            "finished".into(),
        ]
    );
}

#[test]
fn a_served_call_ends_its_step_and_the_clis_own_result_of_it_is_not_passed_on() {
    let outs = replay(
        "tools",
        Steps::new("gpt-5.2", None),
        &["s1-item_1", "s1-item_3"],
    );
    assert_eq!(
        outs,
        [
            format!("started {THREAD} gpt-5.2"),
            "step".into(),
            "thinking **Reading the README**".into(),
            "call s1-item_1 files__read".into(),
            "end".into(),
            "request s1-item_1".into(),
            "step".into(),
            "call s1-item_3 git__status".into(),
            "end".into(),
            "request s1-item_3".into(),
            "step".into(),
            "text The README starts with a title.".into(),
            "usage 800 50 200".into(),
            "finished".into(),
        ]
    );
}

#[test]
fn a_call_papote_never_served_keeps_the_clis_result() {
    let outs = replay("tools", Steps::new("gpt-5.2", None), &["s1-item_1"]);
    assert!(
        outs.contains(&"result s1-item_3 true".to_owned()),
        "{outs:?}"
    );
    assert!(!outs.iter().any(|o| o.starts_with("result s1-item_1")));
}

#[test]
fn a_resumed_thread_keeps_its_id_and_another_id_means_it_was_lost() {
    let kept = replay("resumed", Steps::new("gpt-5.2", Some(THREAD)), &[]);
    assert_eq!(kept[0], format!("started {THREAD} gpt-5.2"));
    assert_eq!(kept.last().map(String::as_str), Some("finished"));
    let mut steps = Steps::new("gpt-5.2", Some("0199a000-0000-7000-8000-000000000001"));
    let first = parsed("resumed").remove(0);
    let outs: Vec<String> = steps.on_parsed(first).iter().map(said).collect();
    assert_eq!(outs, ["lost"]);
    assert!(steps.over);
}

#[test]
fn a_failed_turn_fails_after_noting_the_stream_error() {
    let mut steps = Steps::new("default", None);
    let outs: Vec<String> = parsed("usage_limit")
        .into_iter()
        .flat_map(|p| steps.on_parsed(p))
        .map(|o| said(&o))
        .collect();
    assert_eq!(
        outs,
        [
            format!("started {THREAD} default"),
            "notice Codex CLI: stream disconnected before completion; retrying 1/5".into(),
            format!("fail {:?}", ProviderErrorKind::RateLimit),
        ]
    );
    assert_eq!(
        steps.last_error.as_deref(),
        Some("stream disconnected before completion; retrying 1/5")
    );
}

#[test]
fn a_failed_turn_records_the_usage_it_reported_in_a_step_of_its_own() {
    let mut steps = Steps::new("default", None);
    let usage = Usage {
        input_tokens: 100,
        output_tokens: 7,
        cache_read_tokens: 20,
        cache_write_tokens: 0,
    };
    let failure = ProviderError::new(ProviderErrorKind::Other, "boom");
    let outs: Vec<String> = steps
        .on_parsed(Parsed::Failed(failure, usage))
        .iter()
        .map(said)
        .collect();
    assert_eq!(
        outs,
        [
            "step".to_owned(),
            "usage 100 7 20".into(),
            "end".into(),
            format!("fail {:?}", ProviderErrorKind::Other),
        ]
    );
    assert!(steps.over);
}

#[test]
fn the_clis_own_tools_are_notices_outside_any_step() {
    let outs = replay("own_tools", Steps::new("default", None), &[]);
    assert_eq!(
        outs[1],
        "notice Codex CLI ran a command of its own: bash -lc ls"
    );
    assert_eq!(outs[4], "step");
}
