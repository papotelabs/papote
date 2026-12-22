use super::*;
use serde_json::json;

fn frame(v: &Value) -> RawFrame {
    RawFrame {
        event: None,
        data: v.to_string(),
    }
}

fn done() -> RawFrame {
    RawFrame {
        event: None,
        data: DONE.to_owned(),
    }
}

fn run(chunks: &[Value], with_done: bool) -> Result<Vec<ProviderEvent>, ProviderError> {
    let mut p = CompatParsing.parser();
    let mut out = Vec::new();
    for c in chunks {
        out.extend(p.feed(frame(c))?);
    }
    if with_done {
        out.extend(p.feed(done())?);
    }
    out.extend(p.finish()?);
    Ok(out)
}

fn delta(d: Value) -> Value {
    json!({"choices": [{"index": 0, "delta": d, "finish_reason": null}]})
}

fn finish(reason: &str) -> Value {
    json!({"choices": [{"index": 0, "delta": {}, "finish_reason": reason}]})
}

#[test]
fn text_then_usage_then_done() {
    let out = run(
        &[
            delta(json!({"role": "assistant", "content": ""})),
            delta(json!({"content": "Hel"})),
            delta(json!({"content": "lo"})),
            finish("stop"),
            json!({"choices": [], "usage": {"prompt_tokens": 12, "completion_tokens": 3,
                "prompt_tokens_details": {"cached_tokens": 5}}}),
        ],
        true,
    )
    .unwrap();
    assert_eq!(
        out,
        vec![
            ProviderEvent::TextDelta("Hel".into()),
            ProviderEvent::TextDelta("lo".into()),
            ProviderEvent::Usage(Usage {
                input_tokens: 7,
                output_tokens: 3,
                cache_read_tokens: 5,
                cache_write_tokens: 0,
            }),
            ProviderEvent::Finished("stop".into()),
        ]
    );
}

#[test]
fn tool_calls_are_joined_by_index_and_given_at_the_finish_reason() {
    let piece = |index: u64, id: Option<&str>, name: Option<&str>, args: &str| {
        let mut function = json!({"arguments": args});
        if let Some(n) = name {
            function["name"] = json!(n);
        }
        let mut p = json!({"index": index, "function": function});
        if let Some(id) = id {
            p["id"] = json!(id);
            p["type"] = json!("function");
        }
        delta(json!({"tool_calls": [p]}))
    };
    let mut p = CompatParsing.parser();
    let mut out = Vec::new();
    for c in [
        piece(0, Some("call_a"), Some("files__read"), ""),
        piece(1, Some("call_b"), Some("files__search"), "{\"query\""),
        piece(0, None, None, "{\"path\":"),
        piece(0, None, None, " \"a.rs\"}"),
        piece(1, None, None, ": \"x\"}"),
    ] {
        out.extend(p.feed(frame(&c)).unwrap());
    }
    assert!(out.is_empty(), "nothing before the finish reason");
    let calls = p.feed(frame(&finish("tool_calls"))).unwrap();
    assert_eq!(
        calls,
        vec![
            ProviderEvent::ToolCall {
                id: "call_a".into(),
                name: "files__read".into(),
                input: json!({"path": "a.rs"}),
            },
            ProviderEvent::ToolCall {
                id: "call_b".into(),
                name: "files__search".into(),
                input: json!({"query": "x"}),
            },
        ]
    );
    let end = p.feed(done()).unwrap();
    assert_eq!(
        end.last(),
        Some(&ProviderEvent::Finished("tool_calls".into()))
    );
    assert!(p.finish().unwrap().is_empty());
}

#[test]
fn calls_sharing_index_zero_with_their_own_ids_stay_apart() {
    let out = run(
        &[
            delta(json!({"tool_calls": [
                {"id": "aaaaaaaaa", "function": {"name": "x__a", "arguments": "{}"}, "index": 0},
                {"id": "bbbbbbbbb", "function": {"name": "x__b", "arguments": {"k": 1}}, "index": 0},
            ]})),
            finish("tool_calls"),
        ],
        true,
    )
    .unwrap();
    let calls: Vec<_> = out
        .iter()
        .filter_map(|e| match e {
            ProviderEvent::ToolCall { id, name, input } => {
                Some((id.as_str(), name.as_str(), input.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        calls,
        [
            ("aaaaaaaaa", "x__a", json!({})),
            ("bbbbbbbbb", "x__b", json!({"k": 1}))
        ]
    );
}

#[test]
fn reasoning_and_content_parts_are_read() {
    let out = run(
        &[
            delta(json!({"reasoning_content": "hmm"})),
            delta(json!({"content": [
                {"type": "thinking", "thinking": [{"type": "text", "text": "let me"}]},
                {"type": "text", "text": "Yes"},
            ]})),
            finish("stop"),
        ],
        false,
    )
    .unwrap();
    assert_eq!(out[0], ProviderEvent::ThinkingDelta("hmm".into()));
    assert_eq!(out[1], ProviderEvent::ThinkingDelta("let me".into()));
    assert_eq!(out[2], ProviderEvent::TextDelta("Yes".into()));
    assert_eq!(
        out.last(),
        Some(&ProviderEvent::Finished("stop".into())),
        "a finish reason without [DONE] is a whole answer"
    );
}

#[test]
fn an_error_chunk_a_bad_tool_input_or_a_cut_stream_fails() {
    let err = run(
        &[json!({"error": {"message": "overloaded", "type": "server_error"}})],
        true,
    )
    .unwrap_err();
    assert_eq!(err.kind, ProviderErrorKind::Unavailable);
    let err = run(
        &[
            delta(json!({"tool_calls": [{"index": 0, "id": "c", "function": {"name": "x__y", "arguments": "{\"a\":"}}]})),
            finish("tool_calls"),
        ],
        true,
    )
    .unwrap_err();
    assert!(err.message.contains("tool input not JSON"), "{err:?}");
    let cut = run(&[delta(json!({"content": "x"}))], false).unwrap_err();
    assert_eq!(cut.kind, ProviderErrorKind::Unavailable);
    assert!(
        run(&[json!([1, 2])], true).is_err(),
        "a chunk that is not an object"
    );
}

fn estimate(tokens: u64) -> RawFrame {
    RawFrame {
        event: Some(ESTIMATE.to_owned()),
        data: tokens.to_string(),
    }
}

fn usage_of(input: u64, output: u64) -> ProviderEvent {
    ProviderEvent::Usage(Usage {
        input_tokens: input,
        output_tokens: output,
        ..Usage::default()
    })
}

#[test]
fn usage_is_given_when_read_and_a_failure_does_not_give_it_twice() {
    let mut p = CompatParsing.parser();
    let given = p
        .feed(frame(
            &json!({"choices": [], "usage": {"prompt_tokens": 900, "completion_tokens": 1}}),
        ))
        .unwrap();
    assert_eq!(given, vec![usage_of(900, 1)]);
    assert!(p.salvage().is_empty(), "the engine already has it");
    assert!(p.salvage().is_empty());
}

#[test]
fn the_input_estimate_is_given_first_and_the_services_counts_replace_it() {
    let mut p = CompatParsing.parser();
    // A call stopped here is charged the estimate.
    assert_eq!(p.feed(estimate(120)).unwrap(), vec![usage_of(120, 0)]);
    let out = p
        .feed(frame(
            &json!({"choices": [], "usage": {"prompt_tokens": 100, "completion_tokens": 7}}),
        ))
        .unwrap();
    assert_eq!(out, vec![usage_of(100, 7)], "the whole usage, not a sum");
    assert!(
        p.feed(estimate(999)).unwrap().is_empty(),
        "a late estimate does not overwrite counts"
    );
    let end = p.feed(done()).unwrap();
    assert_eq!(end, vec![ProviderEvent::Finished("stop".into())]);
}

#[test]
fn a_service_with_no_usage_is_charged_the_estimate_and_what_streamed() {
    let mut p = CompatParsing.parser();
    p.feed(estimate(50)).unwrap();
    p.feed(frame(&delta(json!({"content": "x".repeat(40)}))))
        .unwrap();
    p.feed(frame(&finish("stop"))).unwrap();
    let end = p.feed(done()).unwrap();
    assert_eq!(
        end,
        vec![usage_of(50, 10), ProviderEvent::Finished("stop".into())]
    );
}

#[test]
fn a_failure_gives_the_estimate_it_had_not_given() {
    let mut p = CompatParsing.parser();
    p.feed(estimate(30)).unwrap();
    p.feed(frame(&delta(json!({"content": "abcdefgh"}))))
        .unwrap();
    assert!(
        p.feed(frame(&json!({"error": {"message": "boom"}})))
            .is_err()
    );
    assert_eq!(p.salvage(), vec![usage_of(30, 2)]);
    assert!(p.salvage().is_empty());
}

fn cut_chunks(reason: &str) -> Vec<Value> {
    vec![
        delta(
            json!({"tool_calls": [{"index": 0, "id": "c", "function": {"name": "files__write", "arguments": "{\"text\":\"abc"}}]}),
        ),
        finish(reason),
        json!({"choices": [], "usage": {"prompt_tokens": 10, "completion_tokens": 64}}),
    ]
}

#[test]
fn a_cut_at_the_token_limit_inside_a_tool_call_says_so_after_reading_the_usage() {
    let mut p = CompatParsing.parser();
    let mut got = Vec::new();
    for c in cut_chunks("length") {
        got.extend(p.feed(frame(&c)).unwrap());
    }
    // The usage after the cut is read; the error comes when the stream ends.
    assert_eq!(got, vec![usage_of(10, 64)]);
    let err = p.feed(done()).unwrap_err();
    assert_eq!(err.kind, ProviderErrorKind::Other);
    assert!(
        err.message.contains("cut at the token limit") && err.message.contains("files__write"),
        "{err:?}"
    );
    assert!(p.salvage().is_empty(), "the usage was already given");
    // A stream that ends with no `[DONE]` says the same.
    let mut p = CompatParsing.parser();
    for c in cut_chunks("length") {
        p.feed(frame(&c)).unwrap();
    }
    assert!(p.finish().unwrap_err().message.contains("token limit"));
}

#[test]
fn a_broken_tool_input_without_a_cut_is_still_the_plain_error() {
    let err = run(&cut_chunks("tool_calls"), true).unwrap_err();
    assert!(err.message.contains("tool input not JSON"), "{err:?}");
}

#[test]
fn a_text_reply_cut_at_the_token_limit_finishes_as_length() {
    let out = run(&[delta(json!({"content": "x"})), finish("length")], true).unwrap();
    assert_eq!(out.last(), Some(&ProviderEvent::Finished("length".into())));
}
