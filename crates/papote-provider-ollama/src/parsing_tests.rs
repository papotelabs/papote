use super::*;
use serde_json::json;

fn line(v: Value) -> RawFrame {
    RawFrame {
        event: None,
        data: v.to_string(),
    }
}

fn call_frame(input: u64, num_ctx: u64, capped: bool) -> RawFrame {
    RawFrame {
        event: Some(CALL.to_owned()),
        data: json!({ "input": input, "numCtx": num_ctx, "capped": capped }).to_string(),
    }
}

fn said(content: &str, thinking: &str) -> RawFrame {
    line(json!({ "model": "qwen3:4b", "message": {
        "role": "assistant", "content": content, "thinking": thinking }, "done": false }))
}

fn done(prompt: u64, cached: u64, output: u64, reason: &str) -> RawFrame {
    line(
        json!({ "message": { "role": "assistant", "content": "" }, "done": true,
        "done_reason": reason, "prompt_eval_count": prompt,
        "prompt_eval_cached_count": cached, "eval_count": output }),
    )
}

fn usage(input: u64, output: u64, cache_read: u64) -> ProviderEvent {
    ProviderEvent::Usage(Usage {
        input_tokens: input,
        output_tokens: output,
        cache_read_tokens: cache_read,
        cache_write_tokens: 0,
    })
}

#[test]
fn text_thinking_and_usage_stream_then_the_stop_reason() {
    let mut p = OllamaParser::default();
    assert_eq!(
        p.feed(call_frame(40, 8192, false)).unwrap(),
        [usage(40, 0, 0)]
    );
    assert_eq!(
        p.feed(said("", "Let me see.")).unwrap(),
        [ProviderEvent::ThinkingDelta("Let me see.".into())]
    );
    assert_eq!(
        p.feed(said("Hello", "")).unwrap(),
        [ProviderEvent::TextDelta("Hello".into())]
    );
    assert_eq!(
        p.feed(done(187, 129, 64, "stop")).unwrap(),
        [usage(58, 64, 129), ProviderEvent::Finished("stop".into())],
        "the prompt count includes the cached tokens, billed apart"
    );
    assert!(p.finish().unwrap().is_empty());
    assert!(p.salvage().is_empty(), "nothing left once whole");
}

#[test]
fn a_tool_call_comes_whole_with_its_id_or_a_made_one() {
    let mut p = OllamaParser::default();
    let calls = line(
        json!({ "message": { "role": "assistant", "content": "", "tool_calls": [
        { "id": "call_abzl023n", "function": { "index": 0, "name": "files__read",
          "arguments": { "path": "a.rs" } } },
        { "function": { "name": "papote__ask", "arguments": "{\"q\":1}" } },
        { "function": { "name": "git__status" } },
    ] }, "done": false }),
    );
    assert_eq!(
        p.feed(calls).unwrap(),
        [
            ProviderEvent::ToolCall {
                id: "call_abzl023n".into(),
                name: "files__read".into(),
                input: json!({ "path": "a.rs" }),
            },
            ProviderEvent::ToolCall {
                id: "call_1".into(),
                name: "papote__ask".into(),
                input: json!({ "q": 1 }),
            },
            ProviderEvent::ToolCall {
                id: "call_2".into(),
                name: "git__status".into(),
                input: json!({}),
            },
        ]
    );
    let events = p.feed(done(142, 3, 270, "stop")).unwrap();
    assert_eq!(events.last(), Some(&ProviderEvent::Finished("stop".into())));
}

#[test]
fn a_tool_call_with_no_name_or_bad_arguments_is_an_error() {
    let bad_call = |call: Value| {
        let mut p = OllamaParser::default();
        p.feed(line(json!({ "message": { "tool_calls": [call] } })))
            .unwrap_err()
    };
    let e = bad_call(json!({ "function": { "arguments": {} } }));
    assert!(e.message.contains("without a name"), "{e}");
    let e = bad_call(json!({ "function": { "name": "x", "arguments": "[1" } }));
    assert!(e.message.contains("not a JSON object"), "{e}");
    let e = bad_call(json!({ "function": { "name": "x", "arguments": 3 } }));
    assert!(e.message.contains("not a JSON object"), "{e}");
}

#[test]
fn an_error_line_fails_the_answer_with_the_usage_salvaged() {
    let mut p = OllamaParser::default();
    p.feed(call_frame(100, 8192, false)).unwrap();
    p.feed(said("Half", "")).unwrap();
    let e = p
        .feed(line(
            json!({ "error": "model runner has unexpectedly stopped" }),
        ))
        .unwrap_err();
    assert_eq!(e.kind, ProviderErrorKind::Other);
    assert_eq!(e.message, "model runner has unexpectedly stopped");
    assert_eq!(
        p.salvage(),
        [usage(100, 1, 0)],
        "the output estimated from what streamed"
    );
    let full = line(
        json!({ "error": "request (9000 tokens) exceeds the available context size (8192 tokens)" }),
    );
    let e = OllamaParser::default().feed(full).unwrap_err();
    assert_eq!(e.kind, ProviderErrorKind::ContextFull);
}

#[test]
fn a_stream_cut_before_its_done_line_is_an_error() {
    let mut p = OllamaParser::default();
    p.feed(call_frame(10, 8192, false)).unwrap();
    p.feed(said("Hel", "")).unwrap();
    let e = p.finish().unwrap_err();
    assert_eq!(e.kind, ProviderErrorKind::Unavailable);
    assert!(e.message.contains("ended before it was whole"), "{e}");
}

#[test]
fn lines_that_are_not_json_objects_are_errors() {
    let raw = |data: &str| RawFrame {
        event: None,
        data: data.into(),
    };
    let mut p = OllamaParser::default();
    assert!(p.feed(raw("{\"message\":")).is_err());
    assert!(p.feed(raw("[1]")).is_err());
}

#[test]
fn an_answer_that_outgrew_its_context_fails_instead_of_passing_as_whole() {
    // 3626 prompt tokens and 2000 written in a 4096 context: Ollama shifted it.
    let mut p = OllamaParser::default();
    p.feed(call_frame(3000, 4096, false)).unwrap();
    let e = p.feed(done(3626, 0, 2000, "length")).unwrap_err();
    assert_eq!(
        e.kind,
        ProviderErrorKind::Other,
        "a retry is sized from the counts"
    );
    assert!(e.message.contains("dropped the start"), "{e}");
    assert_eq!(
        p.salvage(),
        [usage(3626, 2000, 0)],
        "Ollama's counts are charged"
    );
    // At the model's maximum, a retry would do the same.
    let mut p = OllamaParser::default();
    p.feed(call_frame(3000, 4096, true)).unwrap();
    let e = p.feed(done(3626, 0, 2000, "length")).unwrap_err();
    assert_eq!(e.kind, ProviderErrorKind::ContextFull);
    // Exactly full is whole.
    let mut p = OllamaParser::default();
    p.feed(call_frame(3000, 4096, false)).unwrap();
    let events = p.feed(done(2096, 0, 2000, "length")).unwrap();
    assert_eq!(
        events.last(),
        Some(&ProviderEvent::Finished("length".into()))
    );
}

#[test]
fn without_counts_the_estimate_stands_and_the_reason_defaults_to_stop() {
    let mut p = OllamaParser::default();
    p.feed(call_frame(12, 8192, false)).unwrap();
    p.feed(said("abcdefgh", "")).unwrap();
    let events = p.feed(line(json!({ "done": true }))).unwrap();
    assert_eq!(
        events,
        [usage(12, 2, 0), ProviderEvent::Finished("stop".into())]
    );
}
