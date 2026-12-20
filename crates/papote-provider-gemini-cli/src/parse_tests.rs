//! The parser against the stream fixtures (`tests/fixtures/*.jsonl`).

use super::*;
use serde_json::json;

pub(crate) const TEXT: &str = include_str!("../tests/fixtures/text.jsonl");
pub(crate) const TOOLS: &str = include_str!("../tests/fixtures/tools.jsonl");
pub(crate) const QUOTA: &str = include_str!("../tests/fixtures/quota.jsonl");

pub(crate) fn tools() -> Vec<String> {
    vec![
        "files__read".into(),
        "git__status".into(),
        "papote__ask".into(),
    ]
}

pub(crate) fn parse_all(fixture: &str) -> Vec<Parsed> {
    let parser = Parser::new(tools());
    fixture.lines().filter_map(|l| parser.line(l)).collect()
}

#[test]
fn a_text_answer_skips_the_note_and_the_prompt_and_splits_the_cached_input() {
    let parsed = parse_all(TEXT);
    assert_eq!(
        parsed,
        [
            Parsed::Init {
                session_id: "6f1c2a52-8d0e-4b8f-9a63-2a1f0c7b9d11".into(),
                model: "gemini-2.5-pro".into(),
            },
            Parsed::Text("Hello".into()),
            Parsed::Text(" there.".into()),
            Parsed::Done(Usage {
                input_tokens: 400,
                output_tokens: 50,
                cache_read_tokens: 800,
                cache_write_tokens: 0,
            }),
        ]
    );
}

#[test]
fn tool_calls_take_papotes_names_and_results_keep_their_errors() {
    let parsed = parse_all(TOOLS);
    let calls: Vec<(&str, &str)> = parsed
        .iter()
        .filter_map(|p| match p {
            Parsed::ToolUse { id, name, .. } => Some((id.as_str(), name.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        calls,
        [
            ("files__read-1765965661100-a1", "files__read"),
            ("git__status-1765965661110-b2", "git__status"),
            ("run_shell_command-1765965662000-c3", "run_shell_command"),
        ]
    );
    assert!(parsed.contains(&Parsed::ToolUse {
        id: "files__read-1765965661100-a1".into(),
        name: "files__read".into(),
        input: json!({"path": "README.md"}),
    }));
    assert!(parsed.contains(&Parsed::ToolResult {
        id: "run_shell_command-1765965662000-c3".into(),
        content: "Tool \"run_shell_command\" not found in registry.".into(),
        is_error: true,
    }));
    assert_eq!(
        parsed.last(),
        Some(&Parsed::Done(Usage {
            input_tokens: 8800,
            output_tokens: 300,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
        })),
        "the tokens no count covers are output"
    );
}

#[test]
fn a_quota_failure_is_a_rate_limit_and_a_warning_a_notice() {
    let parsed = parse_all(QUOTA);
    assert_eq!(
        parsed[1],
        Parsed::Notice("Gemini CLI warning: Retrying after a 429 from the API.".into())
    );
    let Parsed::Failed(error, usage) = &parsed[2] else {
        panic!("a failure: {parsed:?}");
    };
    assert_eq!(error.kind, ProviderErrorKind::RateLimit);
    assert!(error.message.starts_with("Gemini CLI: Quota exceeded"));
    assert_eq!(*usage, Usage::default());
}

#[test]
fn a_qualified_name_is_kept_when_papote_offers_it_whole() {
    let parser = Parser::new(tools());
    let named = |name: &str| match parser.line(
        &json!({"type": "tool_use", "tool_name": name, "tool_id": "x", "parameters": {}})
            .to_string(),
    ) {
        Some(Parsed::ToolUse { name, .. }) => name,
        other => panic!("{other:?}"),
    };
    assert_eq!(named("papote__ask"), "papote__ask", "Papote's own plugin");
    assert_eq!(named("mcp_papote_files__read"), "files__read");
    assert_eq!(named("papote__nope"), "papote__nope");
}

#[test]
fn errors_are_sorted_by_their_words() {
    let kind = |t: Option<&str>, m: &str| classify(t, m).kind;
    assert_eq!(
        kind(None, "API key not valid. Please pass a valid API key."),
        ProviderErrorKind::Authentication
    );
    assert_eq!(
        kind(
            None,
            "The input token count (1200000) exceeds the maximum number of tokens"
        ),
        ProviderErrorKind::ContextFull
    );
    assert_eq!(
        kind(None, "The model is overloaded. Please try again later."),
        ProviderErrorKind::Unavailable
    );
    assert_eq!(
        kind(Some("FatalTurnLimitedError"), "Reached max turns"),
        ProviderErrorKind::Other
    );
    let garbage = Parser::new(Vec::new());
    for line in [
        "",
        "not json",
        "[]",
        r#"{"type":"stats"}"#,
        r#"{"type":"init"}"#,
    ] {
        assert_eq!(garbage.line(line), None, "{line}");
    }
}
