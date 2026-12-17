use super::*;

fn frame(v: Value) -> RawFrame {
    RawFrame {
        event: None,
        data: v.to_string(),
    }
}

fn done() -> RawFrame {
    RawFrame {
        event: None,
        data: "[DONE]".into(),
    }
}

fn delta(d: Value) -> Value {
    json!({ "id": "c", "object": "chat.completion.chunk", "choices": [{ "index": 0, "delta": d, "finish_reason": null }] })
}

fn finish(reason: &str) -> Value {
    json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": reason }] })
}

fn run(frames: Vec<RawFrame>) -> Result<Vec<ProviderEvent>, ProviderError> {
    let mut p = CompatParsing.parser();
    let mut out = Vec::new();
    for f in frames {
        out.extend(p.feed(f)?);
    }
    out.extend(p.finish()?);
    Ok(out)
}

#[test]
fn text_streamed_tool_calls_and_usage() {
    let out = run(vec![
        frame(delta(json!({ "role": "assistant", "content": "" }))),
        frame(delta(json!({ "content": "Hel" }))),
        frame(delta(json!({ "content": "lo" }))),
        frame(delta(json!({ "tool_calls": [
            { "index": 0, "id": "call_1", "type": "function", "function": { "name": "papote__ask", "arguments": "" } },
        ] }))),
        frame(delta(json!({ "tool_calls": [{ "index": 0, "function": { "arguments": "{\"questions\":" } }] }))),
        frame(delta(json!({ "tool_calls": [
            { "index": 1, "id": "call_2", "function": { "name": "files__read", "arguments": "" } },
            { "index": 0, "function": { "arguments": " []}" } },
        ] }))),
        frame(finish("tool_calls")),
        frame(json!({ "choices": [], "usage": {
            "prompt_tokens": 120, "completion_tokens": 40, "total_tokens": 160,
            "prompt_tokens_details": { "cached_tokens": 100 },
        } })),
        done(),
    ])
    .unwrap();
    assert_eq!(
        out,
        vec![
            ProviderEvent::TextDelta("Hel".into()),
            ProviderEvent::TextDelta("lo".into()),
            ProviderEvent::ToolCall {
                id: "call_1".into(),
                name: "papote__ask".into(),
                input: json!({ "questions": [] }),
            },
            ProviderEvent::ToolCall {
                id: "call_2".into(),
                name: "files__read".into(),
                input: json!({}),
            },
            ProviderEvent::Usage(Usage {
                input_tokens: 20,
                output_tokens: 40,
                cache_read_tokens: 100,
                cache_write_tokens: 0,
            }),
            ProviderEvent::Finished("tool_calls".into()),
        ]
    );
}

#[test]
fn reasoning_and_refusals_pass_through() {
    let out = run(vec![
        frame(delta(json!({ "reasoning_content": "Let me" }))),
        frame(delta(json!({ "reasoning": " think" }))),
        frame(delta(json!({ "refusal": "I can't." }))),
        frame(finish("stop")),
        done(),
    ])
    .unwrap();
    assert_eq!(out[0], ProviderEvent::ThinkingDelta("Let me".into()));
    assert_eq!(out[1], ProviderEvent::ThinkingDelta(" think".into()));
    assert_eq!(out[2], ProviderEvent::TextDelta("I can't.".into()));
    assert_eq!(out.last(), Some(&ProviderEvent::Finished("stop".into())));
}

#[test]
fn calls_without_an_index_or_an_id_are_still_kept_apart() {
    let out = run(vec![
        frame(delta(json!({ "tool_calls": [
            { "id": "a", "function": { "name": "x__one", "arguments": { "k": 1 } } },
            { "id": "b", "function": { "name": "x__two", "arguments": "{}" } },
        ] }))),
        frame(delta(
            json!({ "tool_calls": [{ "index": 5, "function": { "name": "x__three" } }] }),
        )),
        frame(finish("tool_calls")),
    ])
    .unwrap();
    let calls: Vec<(String, String)> = out
        .iter()
        .filter_map(|e| match e {
            ProviderEvent::ToolCall { id, name, .. } => Some((id.clone(), name.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        calls,
        [("a", "x__one"), ("b", "x__two"), ("call_5", "x__three")]
            .map(|(a, b)| (a.to_owned(), b.to_owned()))
    );
    assert_eq!(
        out.last(),
        Some(&ProviderEvent::Finished("tool_calls".into())),
        "a finish reason without [DONE] ends the answer"
    );
}

#[test]
fn other_choices_and_frames_after_done_are_ignored() {
    let out = run(vec![
        frame(json!({ "choices": [{ "index": 1, "delta": { "content": "other" } }] })),
        frame(delta(json!({ "content": "mine" }))),
        done(),
        frame(delta(json!({ "content": "late" }))),
    ])
    .unwrap();
    assert_eq!(
        out,
        vec![
            ProviderEvent::TextDelta("mine".into()),
            ProviderEvent::Usage(Usage::default()),
            ProviderEvent::Finished("stop".into()),
        ]
    );
}

#[test]
fn errors_bad_calls_and_a_cut_stream_fail() {
    let err = run(vec![frame(
        json!({ "error": { "type": "server_error", "message": "boom" } }),
    )])
    .unwrap_err();
    assert_eq!(err.kind, ProviderErrorKind::Unavailable);
    let err = run(vec![RawFrame {
        event: Some("error".into()),
        data: "rate limited".into(),
    }])
    .unwrap_err();
    assert_eq!(err.message, "rate limited");
    let cut = run(vec![frame(delta(json!({ "content": "x" })))]).unwrap_err();
    assert_eq!(cut.kind, ProviderErrorKind::Unavailable);
    let nameless = run(vec![
        frame(delta(json!({ "tool_calls": [{ "index": 0, "id": "c" }] }))),
        frame(finish("tool_calls")),
    ])
    .unwrap_err();
    assert!(nameless.message.contains("without a name"));
    let not_json = run(vec![
        frame(delta(json!({ "tool_calls": [{ "index": 0, "function": { "name": "x", "arguments": "{\"a\": " } }] }))),
        frame(finish("tool_calls")),
    ])
    .unwrap_err();
    assert!(not_json.message.contains("tool input not JSON"));
    let capped = run(vec![
        frame(delta(json!({ "tool_calls": [{ "index": 0, "function": { "name": "x", "arguments": "{\"a\": " } }] }))),
        frame(finish("length")),
    ])
    .unwrap_err();
    assert!(capped.message.contains("output cap"), "{capped}");
    let late = run(vec![
        frame(finish("stop")),
        frame(delta(
            json!({ "tool_calls": [{ "index": 0, "function": { "name": "x" } }] }),
        )),
    ])
    .unwrap_err();
    assert!(late.message.contains("after the answer's end"));
}

#[test]
fn too_many_calls_or_too_much_input_is_refused() {
    let calls: Vec<Value> = (0..=MAX_TOOL_CALLS as u64)
        .map(|i| json!({ "index": i, "id": format!("c{i}"), "function": { "name": "x" } }))
        .collect();
    let err = run(vec![frame(delta(json!({ "tool_calls": calls })))]).unwrap_err();
    assert!(err.message.contains("tool calls"), "{err:?}");
    let piece = "x".repeat(4 * 1024 * 1024);
    let frames = (0..5)
        .map(|_| frame(delta(json!({ "tool_calls": [{ "index": 0, "function": { "name": "x", "arguments": piece } }] }))))
        .collect();
    let err = run(frames).unwrap_err();
    assert!(err.message.contains("16 MiB"), "{err:?}");
}

#[test]
fn the_usage_read_is_salvaged_once_when_the_answer_fails() {
    let mut p = CompatParsing.parser();
    p.feed(frame(
        json!({ "choices": [], "usage": { "prompt_tokens": 900, "completion_tokens": 3 } }),
    ))
    .unwrap();
    let saved = p.salvage();
    assert_eq!(
        saved,
        vec![ProviderEvent::Usage(Usage {
            input_tokens: 900,
            output_tokens: 3,
            ..Usage::default()
        })]
    );
    assert!(p.salvage().is_empty());
    let mut empty = CompatParsing.parser();
    assert!(empty.salvage().is_empty(), "nothing read, nothing counted");
}
