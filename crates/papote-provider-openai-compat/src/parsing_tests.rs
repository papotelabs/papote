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

#[test]
fn salvage_gives_the_usage_read_once() {
    let mut p = CompatParsing.parser();
    p.feed(frame(
        &json!({"choices": [], "usage": {"prompt_tokens": 900, "completion_tokens": 1}}),
    ))
    .unwrap();
    assert_eq!(
        p.salvage(),
        vec![ProviderEvent::Usage(Usage {
            input_tokens: 900,
            output_tokens: 1,
            ..Usage::default()
        })]
    );
    assert!(p.salvage().is_empty());
}
