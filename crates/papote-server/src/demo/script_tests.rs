use super::script::{find_block, parse};
use super::tests::{message, request};
use super::*;

/// A request whose user message is a `demo` block holding `steps`.
fn scripted_request(steps: &str) -> ModelRequest {
    request(&format!("Go\n```demo\n{steps}\n```\nthanks"), false)
}

/// An assistant turn that called `tool`, and the tool's answer.
fn exchange(r: &mut ModelRequest, tool: &str, answer: &str) {
    r.messages.push(message(
        Role::Assistant,
        vec![Block::ToolCall {
            id: papote_core::ids::ToolCallId("t1".into()),
            name: tool.into(),
            input: json!({}),
            started_at: None,
        }],
    ));
    r.messages.push(message(
        Role::Tool,
        vec![Block::Text {
            text: answer.into(),
        }],
    ));
}

/// Every event of the turn, or its error.
async fn events(r: &ModelRequest) -> Result<Vec<ProviderEvent>, ProviderError> {
    let mut stream = DemoProvider.stream(r).await?;
    let mut all = Vec::new();
    while let Some(event) = stream.next_event().await.transpose()? {
        all.push(event);
    }
    Ok(all)
}

fn text(events: &[ProviderEvent]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            ProviderEvent::TextDelta(t) => Some(t.as_str()),
            _ => None,
        })
        .collect()
}

fn calls(events: &[ProviderEvent]) -> Vec<(String, serde_json::Value)> {
    events
        .iter()
        .filter_map(|e| match e {
            ProviderEvent::ToolCall { name, input, .. } => Some((name.clone(), input.clone())),
            _ => None,
        })
        .collect()
}

fn stop(events: &[ProviderEvent]) -> Option<&str> {
    events.iter().find_map(|e| match e {
        ProviderEvent::Finished(s) => Some(s.as_str()),
        _ => None,
    })
}

#[test]
fn a_block_is_found_and_parsed_as_an_array_or_an_object() {
    assert_eq!(
        find_block("hi\n```demo\n[1]\n```\n").as_deref(),
        Some("[1]")
    );
    assert_eq!(find_block("```demo\n[1]").as_deref(), Some("[1]"));
    assert_eq!(find_block("```json\n[1]\n```"), None);
    assert_eq!(find_block("no block"), None);
    assert_eq!(
        parse(r#"[{"say":"a"},{"call":"x.y"}]"#).map(|s| s.len()),
        Ok(2)
    );
    assert_eq!(parse(r#"{"steps":[{"say":"a"}]}"#).map(|s| s.len()), Ok(1));
    assert!(parse("[").is_err());
    assert!(parse(r#"[{"sey":"a"}]"#).is_err_and(|e| e.contains("sey")));
    assert!(parse(r#"{"stepz":[]}"#).is_err());
}

#[tokio::test]
async fn the_step_follows_the_assistant_messages_after_the_script() -> Result<(), ProviderError> {
    let mut r = scripted_request(
        r#"[{"say":"one","delayMs":0},{"call":"files.read","input":{"path":"a"}},{"say":"three","delayMs":0}]"#,
    );
    let first = events(&r).await?;
    assert_eq!(
        (text(&first).as_str(), stop(&first)),
        ("one", Some("end_turn"))
    );

    r.messages.push(message(Role::Assistant, vec![]));
    let second = events(&r).await?;
    assert_eq!(
        calls(&second),
        [("files__read".to_owned(), json!({"path": "a"}))]
    );
    assert_eq!(stop(&second), Some("tool_use"));

    r.messages.push(message(Role::Assistant, vec![]));
    assert_eq!(text(&events(&r).await?), "three");

    // Out of steps: the turn ends with no text.
    r.messages.push(message(Role::Assistant, vec![]));
    let done = events(&r).await?;
    assert_eq!((text(&done).as_str(), stop(&done)), ("", Some("end_turn")));
    assert!(calls(&done).is_empty());
    Ok(())
}

#[tokio::test]
async fn names_are_wired_and_calls_come_after_the_text() -> Result<(), ProviderError> {
    let r = scripted_request(
        r#"[{"say":"go","delayMs":0,"calls":[{"call":"git.status"},{"call":"git__log","input":{"limit":3}}]}]"#,
    );
    let all = events(&r).await?;
    assert_eq!(
        calls(&all),
        [
            ("git__status".to_owned(), json!({})),
            ("git__log".to_owned(), json!({"limit": 3})),
        ]
    );
    assert!(matches!(all.first(), Some(ProviderEvent::TextDelta(_))));
    assert!(matches!(all[1], ProviderEvent::ToolCall { .. }));
    // The tool is not offered (`request` has none) and is called all the same.
    Ok(())
}

#[tokio::test]
async fn result_fills_in_the_last_tool_answer_and_usage_is_reported() -> Result<(), ProviderError> {
    let mut r = scripted_request(
        r#"[{"call":"a.b"},{"say":"Got {{result}}!","delayMs":0,"usage":{"input":7,"output":3},"stop":"max_tokens"}]"#,
    );
    exchange(&mut r, "a.b", "42");
    let all = events(&r).await?;
    assert_eq!(text(&all), "Got 42!");
    assert_eq!(stop(&all), Some("max_tokens"));
    let usage = all.iter().find_map(|e| match e {
        ProviderEvent::Usage(u) => Some((u.input_tokens, u.output_tokens)),
        _ => None,
    });
    assert_eq!(usage, Some((7, 3)));
    Ok(())
}

#[tokio::test]
async fn an_error_step_fails_the_call_with_the_closest_kind() {
    use papote_core::provider::ProviderErrorKind::{Other, RateLimit, Unavailable};
    for (word, kind) in [
        ("overloaded", Unavailable),
        ("rate_limit", RateLimit),
        ("boom", Other),
    ] {
        let r = scripted_request(&format!(r#"[{{"error":"{word}"}}]"#));
        let error = events(&r).await.expect_err(word);
        assert_eq!((error.kind, error.message.as_str()), (kind, word));
    }
}

#[tokio::test]
async fn a_malformed_script_is_said_not_failed() -> Result<(), ProviderError> {
    for steps in ["[", r#"[{"sey":"x"}]"#] {
        let said = text(&events(&scripted_request(steps)).await?);
        assert!(said.starts_with("Demo script error: "), "{said}");
    }
    Ok(())
}

#[tokio::test]
async fn a_script_does_not_carry_to_a_later_user_message() -> Result<(), ProviderError> {
    let mut r = scripted_request(r#"[{"say":"scripted"}]"#);
    r.messages.push(message(Role::Assistant, vec![]));
    r.messages.push(message(
        Role::User,
        vec![Block::Text {
            text: "hello".into(),
        }],
    ));
    assert_eq!(text(&events(&r).await?), "You said: hello");
    Ok(())
}
