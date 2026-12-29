//! The parser over lines recorded from `claude` 2.1.319 (`tests/fixtures`, scrubbed) and
//! lines written from its documentation where no run produced them.

use super::*;
use serde_json::json;

const TEXT: &str = include_str!("../tests/fixtures/text.jsonl");
const THINKING: &str = include_str!("../tests/fixtures/thinking.jsonl");
const MISSING: &str = include_str!("../tests/fixtures/missing_session.jsonl");
const TOOLS: &str = include_str!("../tests/fixtures/tools.jsonl");
const BUDGET: &str = include_str!("../tests/fixtures/budget.jsonl");

fn all(text: &str) -> Vec<Parsed> {
    let mut p = Parser::default();
    text.lines().flat_map(|l| p.feed(l, 1_000)).collect()
}

fn texts(out: &[Parsed]) -> String {
    out.iter()
        .filter_map(|p| match p {
            Parsed::Model(ProviderEvent::TextDelta(t)) => Some(t.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_text_answer_is_one_step_with_its_usage_then_done() {
    let out = all(TEXT);
    // Recorded with no MCP server: the init check refuses it, failing closed.
    assert!(matches!(&out[0], Parsed::Failed(e) if e.message.contains("server missing")));
    let rest: Vec<&Parsed> = out[1..]
        .iter()
        .filter(|p| !matches!(p, Parsed::Plan(_)))
        .collect();
    assert_eq!(rest[0], &Parsed::StepStarted);
    assert_eq!(
        texts(&out),
        "Hi there!",
        "the assistant copy is not added twice"
    );
    let usage = out.iter().find_map(|p| match p {
        Parsed::Model(ProviderEvent::Usage(u)) => Some(*u),
        _ => None,
    });
    assert_eq!(
        usage,
        Some(Usage {
            input_tokens: 2,
            output_tokens: 7,
            cache_read_tokens: 0,
            cache_write_tokens: 646,
        })
    );
    let n = out.len();
    assert_eq!(out[n - 5], Parsed::StepEnded);
    match &out[n - 4] {
        Parsed::Plan(plan) => {
            assert_eq!(plan.status, "allowed");
            assert_eq!(plan.limit_type.as_deref(), Some("five_hour"));
            assert_eq!(plan.five_hour.as_ref().map(|w| w.utilization), Some(0.64));
            assert!(!plan.using_overage);
            assert_eq!(plan.models, None, "the recorded report has no model's week");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(out[n - 3], Parsed::ContextWindow(1_000_000));
    // Its own cost of the run, $0.0001329, before the end.
    assert_eq!(out[n - 2], Parsed::Cost { micros: 133 });
    assert_eq!(out[n - 1], Parsed::Done);
}

/// A streamed call's cost as the engine prices it: Claude Code's price, 1.25 × input for the
/// API's 5-minute writes raised to the CLI's 2 × for 1 hour.
fn streamed_cost(usage: serde_json::Value) -> u64 {
    let price = crate::cache_price::one_hour_price(papote_core::provider::ModelPrice {
        input: 1.0,
        output: 5.0,
        cache_read: 0.1,
        cache_write: 1.25,
    });
    price.cost_micros(&super::usage(&usage))
}

#[test]
fn cache_writes_of_a_call_with_a_breakdown_cost_one_hour() {
    let breakdown = json!({
        "cache_creation_input_tokens": 1000,
        "cache_creation": { "ephemeral_5m_input_tokens": 0, "ephemeral_1h_input_tokens": 1000 },
    });
    assert_eq!(super::usage(&breakdown).cache_write_tokens, 1000);
    assert_eq!(streamed_cost(breakdown), 2000);
}

#[test]
fn cache_writes_of_a_call_without_a_breakdown_cost_one_hour() {
    assert_eq!(
        streamed_cost(json!({ "cache_creation_input_tokens": 1000 })),
        2000
    );
}

#[test]
fn the_result_reports_the_running_models_context_window() {
    let usage = json!({
        "claude-haiku-5-5": { "contextWindow": 200_000 },
        "claude-opus-5-5": { "contextWindow": 1_000_000 },
    });
    assert_eq!(
        context_window(&usage, Some("claude-haiku-5-5")),
        Some(200_000)
    );
    assert_eq!(
        context_window(&usage, Some("opus")),
        Some(1_000_000),
        "a model not listed takes the largest"
    );
    assert_eq!(context_window(&usage, None), Some(1_000_000));
    assert_eq!(context_window(&json!({}), Some("opus")), None);
    assert_eq!(
        context_window(&json!({ "m": { "contextWindow": 0 } }), None),
        None
    );
}

#[test]
fn a_models_week_is_kept_by_its_name() {
    let mut p = Parser::default();
    let line = json!({"type": "rate_limit_event", "rate_limit_info": {"status": "allowed",
        "isUsingOverage": false, "unifiedWindows": {
            "five_hour": {"utilization": 0.1, "resetsAt": 100},
            "seven_day": {"utilization": 0.2, "resetsAt": 200},
            "seven_day_fable": {"utilization": 0.3, "resetsAt": 300},
            "seven_day_": {"utilization": 0.9},
            "seven_day_opus": "not a window"}}});
    let said = p.feed(&line.to_string(), 0);
    let plan = said
        .iter()
        .find_map(|x| match x {
            Parsed::Plan(plan) => Some(plan),
            _ => None,
        })
        .expect("a plan report");
    let models = plan.models.as_ref().expect("a model's week");
    assert_eq!(models.keys().collect::<Vec<_>>(), ["fable"]);
    assert_eq!(models["fable"].utilization, 0.3);
    assert_eq!(models["fable"].resets_at, Some(300));
}

#[test]
fn the_overage_week_is_not_a_model() {
    let mut p = Parser::default();
    let line = json!({"type": "rate_limit_event", "rate_limit_info": {"status": "allowed",
        "isUsingOverage": false, "unifiedWindows": {
            "seven_day_overage_included": {"utilization": 0.4, "resetsAt": 400},
            "seven_day_overage_other": {"utilization": 0.5},
            "seven_day_fable": {"utilization": 0.3, "resetsAt": 300}}}});
    let plan = p
        .feed(&line.to_string(), 0)
        .into_iter()
        .find_map(|x| match x {
            Parsed::Plan(plan) => Some(plan),
            _ => None,
        })
        .expect("a plan report");
    let models = plan.models.as_ref().expect("a model's week");
    assert_eq!(models.keys().collect::<Vec<_>>(), ["fable"]);
    let overage = plan.seven_day_overage.as_ref().expect("the overage week");
    assert_eq!(overage.utilization, 0.4);
    assert_eq!(overage.resets_at, Some(400));
}

#[test]
fn an_event_with_one_window_gives_only_that_window() {
    let mut p = Parser::default();
    let line = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1796745600,"rateLimitType":"seven_day","overageStatus":"rejected","overageDisabledReason":"org_level_disabled","isUsingOverage":false,"unifiedWindows":{"seven_day":{"utilization":0.16,"resetsAt":1796745600,"status":"allowed"}}}}"#;
    let plan = p
        .feed(line, 0)
        .into_iter()
        .find_map(|x| match x {
            Parsed::Plan(plan) => Some(plan),
            _ => None,
        })
        .expect("a plan report");
    assert_eq!(plan.limit_type.as_deref(), Some("seven_day"));
    assert_eq!(plan.seven_day.as_ref().map(|w| w.utilization), Some(0.16));
    assert_eq!(plan.five_hour, None);
    assert_eq!(plan.models, None);
}

#[test]
fn reasoning_arrives_empty_and_is_not_kept() {
    let out = all(THINKING);
    assert!(
        !out.iter()
            .any(|p| matches!(p, Parsed::Model(ProviderEvent::ThinkingDelta(_)))),
        "claude sends no reasoning text"
    );
    assert!(texts(&out).to_lowercase().contains("no"));
}

#[test]
fn a_stop_at_the_budget_is_read_as_the_cost_cap() {
    assert_eq!(all(BUDGET).last(), Some(&Parsed::BudgetReached));
}

#[test]
fn a_session_claude_does_not_have_is_lost() {
    assert_eq!(all(MISSING), vec![Parsed::SessionLost]);
}

#[test]
fn tool_calls_are_announced_once_with_their_wire_name() {
    let out = all(TOOLS);
    let calls: Vec<(String, String)> = out
        .iter()
        .filter_map(|p| match p {
            Parsed::Model(ProviderEvent::ToolCall { id, name, .. }) => {
                Some((id.clone(), name.clone()))
            }
            _ => None,
        })
        .collect();
    assert!(!calls.is_empty());
    assert!(calls.iter().all(|(_, n)| !n.starts_with("mcp__")));
    let mut ids: Vec<&String> = calls.iter().map(|(i, _)| i).collect();
    ids.dedup();
    assert_eq!(ids.len(), calls.len(), "each call once");
    assert!(matches!(out[0], Parsed::Init { .. }), "{:?}", out[0]);
    assert_eq!(out.last(), Some(&Parsed::Done));
}

#[test]
fn init_refuses_a_builtin_tool() {
    let line = json!({"type": "system", "subtype": "init", "session_id": "s", "model": "m",
        "tools": ["mcp__papote__files__read", "Bash"],
        "mcp_servers": [{"name": "papote", "status": "connected"}]});
    let out = Parser::default().feed(&line.to_string(), 0);
    assert!(matches!(&out[0], Parsed::Failed(e) if e.message.contains("Bash")));
    let ok = json!({"type": "system", "subtype": "init", "session_id": "s", "model": "m",
        "tools": ["mcp__papote__files__read"],
        "mcp_servers": [{"name": "papote", "status": "connected"}]});
    assert_eq!(
        Parser::default().feed(&ok.to_string(), 0),
        vec![Parsed::Init {
            session_id: "s".into(),
            model: "m".into()
        }]
    );
}

#[test]
fn init_without_a_list_of_tools_fails_the_check() {
    let connected = json!([{"name": "papote", "status": "connected"}]);
    for tools in [
        None,
        Some(json!(null)),
        Some(json!("Bash")),
        Some(json!({"0": "Bash"})),
    ] {
        let mut line = json!({"type": "system", "subtype": "init", "session_id": "s",
            "model": "m", "mcp_servers": connected});
        if let (Some(obj), Some(tools)) = (line.as_object_mut(), tools.clone()) {
            obj.insert("tools".into(), tools);
        }
        let out = Parser::default().feed(&line.to_string(), 0);
        assert!(
            matches!(&out[0], Parsed::Failed(e) if e.message.contains("no list of tools")),
            "{tools:?}: {out:?}"
        );
    }
    // An empty list is a list: nothing foreign in it.
    let empty = json!({"type": "system", "subtype": "init", "session_id": "s", "model": "m",
        "tools": [], "mcp_servers": connected});
    assert!(matches!(
        Parser::default().feed(&empty.to_string(), 0)[0],
        Parsed::Init { .. }
    ));
}

#[test]
fn a_good_result_with_an_unknown_terminal_reason_fails_other() {
    let good = |reason: &str| {
        json!({"type": "result", "subtype": "success", "is_error": false, "result": "ok",
            "terminal_reason": reason})
        .to_string()
    };
    let out = Parser::default().feed(&good("a_new_reason"), 0);
    let Parsed::Failed(e) = &out[0] else {
        panic!("{out:?}");
    };
    assert_eq!(e.kind, ProviderErrorKind::Other);
    assert!(e.message.contains("a_new_reason"), "{}", e.message);
    let known = Parser::default().feed(&good("completed"), 0);
    assert_eq!(known, [Parsed::Done]);
}

#[test]
fn permission_denials_are_read_by_tool() {
    let v = json!({"permission_denials": [{"tool_name": "Bash", "tool_use_id": "t"}, {}]});
    assert_eq!(crate::parse::denied_tools(&v), ["Bash", "a tool"]);
    assert!(crate::parse::denied_tools(&json!({"permission_denials": []})).is_empty());
}

#[test]
fn failures_map_to_the_turn_failed_reasons() {
    let result = |extra: Value| {
        let mut v = json!({"type": "result", "subtype": "error_during_execution",
            "is_error": true, "result": "boom"});
        if let (Some(v), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
            v.extend(extra.clone());
        }
        v.to_string()
    };
    let kind = |p: &mut Parser, extra: Value| match p.feed(&result(extra), 1_000).remove(0) {
        Parsed::Failed(e) => (e.kind, e.retry_after_seconds),
        other => panic!("{other:?}"),
    };
    let mut p = Parser::default();
    use ProviderErrorKind::*;
    assert_eq!(
        kind(&mut p, json!({"api_error_status": 401})).0,
        Authentication
    );
    assert_eq!(
        kind(&mut p, json!({"api_error_status": 529})).0,
        Unavailable
    );
    assert_eq!(kind(&mut p, json!({})).0, Other);
    assert_eq!(
        kind(
            &mut p,
            json!({"result": "Not logged in · Please run /login"})
        )
        .0,
        Authentication
    );
    // A retry's error names the kind of the failure that follows.
    let retry = json!({"type": "system", "subtype": "api_retry", "attempt": 2,
        "max_retries": 10, "error": "overloaded"});
    let said = p.feed(&retry.to_string(), 0);
    assert_eq!(
        said,
        vec![Parsed::Notice(
            "Claude Code is retrying: overloaded (attempt 2 of 10)".into()
        )]
    );
    assert_eq!(kind(&mut p, json!({})).0, Unavailable);
    // A refused rate limit: the wait is until it resets.
    let mut p = Parser::default();
    let limit = json!({"type": "rate_limit_event", "rate_limit_info": {"status": "rejected",
        "resetsAt": 4_600, "rateLimitType": "five_hour", "isUsingOverage": false}});
    p.feed(&limit.to_string(), 1_000);
    assert_eq!(kind(&mut p, json!({})), (RateLimit, Some(3_600)));
}

#[test]
fn a_result_claude_made_for_a_call_is_reported_and_junk_is_ignored() {
    let line = json!({"type": "user", "message": {"content": [{"type": "tool_result",
        "tool_use_id": "toolu_9", "content": [{"type": "text", "text": "refused"}],
        "is_error": true}]}});
    let mut p = Parser::default();
    assert_eq!(
        p.feed(&line.to_string(), 0),
        vec![Parsed::AgentResult {
            call_id: "toolu_9".into(),
            content: "refused".into(),
            is_error: true
        }]
    );
    assert!(p.feed("not json", 0).is_empty());
    assert!(p.feed(r#"{"type":"new_kind","x":1}"#, 0).is_empty());
}

#[test]
fn each_echo_after_the_prompts_says_a_queued_message_was_read() {
    // `--replay-user-messages`: each stdin line comes back as a user line when read.
    let echo = |text: &str| {
        json!({"type": "user", "message": {"role": "user",
            "content": [{"type": "text", "text": text}]}, "parent_tool_use_id": null})
        .to_string()
    };
    let mut p = Parser::default();
    assert!(p.feed(&echo("Fix the build"), 0).is_empty(), "the prompt's");
    // Tool results between them are no echo, and count none.
    let result = json!({"type": "user", "message": {"content": [{"type": "tool_result",
        "tool_use_id": "toolu_1", "content": "ok"}]}});
    assert!(matches!(
        p.feed(&result.to_string(), 0)[..],
        [Parsed::AgentResult { .. }]
    ));
    assert_eq!(p.feed(&echo("Use port 8080"), 0), vec![Parsed::UserRead]);
    // Content as a plain string, and images alone, echo too.
    let plain = json!({"type": "user", "message": {"role": "user", "content": "And test it"}});
    assert_eq!(p.feed(&plain.to_string(), 0), vec![Parsed::UserRead]);
    let image = json!({"type": "user", "message": {"role": "user", "content": [
        {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": ""}}]}});
    assert_eq!(p.feed(&image.to_string(), 0), vec![Parsed::UserRead]);
    // A line claude made itself, or a nested agent's, is not one.
    let meta = json!({"type": "user", "isMeta": true, "message": {"role": "user",
        "content": [{"type": "text", "text": "note"}]}});
    assert!(p.feed(&meta.to_string(), 0).is_empty());
    let nested = json!({"type": "user", "parent_tool_use_id": "toolu_2", "message": {
        "role": "user", "content": [{"type": "text", "text": "sub"}]}});
    assert!(p.feed(&nested.to_string(), 0).is_empty());
}

#[test]
fn the_recorded_segments_hold_no_echo() {
    for fixture in [TEXT, THINKING, MISSING, TOOLS, BUDGET] {
        assert!(!all(fixture).contains(&Parsed::UserRead));
    }
}

#[test]
fn an_image_claude_could_not_read_fails_the_segment() {
    // The line `claude` 2.1.319 wrote for a corrupt PNG, before going on without it.
    let line = json!({"type": "assistant", "message": {"id": "dae3a60b", "model": "<synthetic>",
        "role": "assistant", "type": "message", "stop_reason": "tool_use",
        "content": [{"type": "text", "text": "API Error: an image in the conversation could \
        not be processed and was removed. Re-read the file with a different approach if you \
        still need it."}]}});
    let mut p = Parser::default();
    let out = p.feed(&line.to_string(), 0);
    let [Parsed::Failed(error)] = out.as_slice() else {
        panic!("one failure expected: {out:?}");
    };
    assert_eq!(error.kind, ProviderErrorKind::Other);
    assert!(
        error
            .message
            .starts_with("Claude Code could not read an image of the message (API Error: an image")
    );
    // The model's own text about images is an answer, not a failure.
    let answer = json!({"type": "assistant", "message": {"model": "claude-haiku-5-5",
        "content": [{"type": "text", "text": "API Error: an image is shown"}]}});
    assert!(matches!(
        Parser::default().feed(&answer.to_string(), 0).as_slice(),
        [Parsed::Model(ProviderEvent::TextDelta(_))]
    ));
}

/// Written from `claude --help` (`--prompt-suggestions`); no run recorded it yet.
#[test]
fn a_prompt_suggestion_is_the_next_message_and_an_empty_one_is_none() {
    let line = json!({"type": "prompt_suggestion", "suggestion": "  Run the tests  ",
        "session_id": "u-1", "uuid": "x"});
    assert_eq!(
        Parser::default().feed(&line.to_string(), 0),
        vec![Parsed::Suggestion("Run the tests".into())]
    );
    let empty = json!({"type": "prompt_suggestion", "suggestion": " "});
    assert!(Parser::default().feed(&empty.to_string(), 0).is_empty());
}
