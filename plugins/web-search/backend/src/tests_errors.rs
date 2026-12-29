//! Each failure the model is told about: a bad answer, a missing, locked or refused key, a rate
//! limit, a timeout and the other statuses. No real network.

use crate::plugin::{WHERE_TO_SET, retry_after, wait_words};
use crate::tests::{failure, run};
use serde_json::json;

#[test]
fn an_answer_that_is_not_json_is_an_error() {
    let text = failure(200, &[], b"<html>Bad gateway</html>");
    assert!(text.contains("not JSON"), "{text}");
}

#[test]
fn a_refused_key_says_where_to_set_it() {
    for status in [401, 403] {
        let text = failure(
            status,
            &[],
            br#"{"error":{"detail":"Unable to validate subscription token"}}"#,
        );
        assert!(
            text.contains(&format!("HTTP {status}")) && text.contains("refused the API key"),
            "{text}"
        );
        assert!(
            text.contains(WHERE_TO_SET) && text.contains("https://brave.com/search/api/"),
            "{text}"
        );
    }
}

#[test]
fn a_missing_key_says_where_to_set_it() {
    let (result, sent) = run(
        json!({ "query": "rust" }),
        Err("refused by the Papote sandbox: the secret \"braveApiKey\" has no value: the person has not set it".into()),
    );
    assert!(result.is_error);
    assert!(
        result.text.starts_with("No Brave Search API key is set."),
        "{}",
        result.text
    );
    assert!(result.text.contains(WHERE_TO_SET), "{}", result.text);
    assert_eq!(sent.borrow().len(), 1);
}

#[test]
fn a_locked_secret_store_is_said() {
    let (result, _) = run(
        json!({ "query": "rust" }),
        Err("refused by the Papote sandbox: the secret store is locked".into()),
    );
    assert!(
        result.is_error && result.text.contains("secret store is locked"),
        "{}",
        result.text
    );
}

#[test]
fn a_rate_limit_says_when_to_retry() {
    let text = failure(429, &[("Retry-After", "30")], b"");
    assert!(
        text.contains("rate limit") && text.contains("retry in about 30 seconds"),
        "{text}"
    );
    // Brave's own headers: the per-second window is free again in 1 s, the month is spent.
    let text = failure(
        429,
        &[
            ("x-ratelimit-remaining", "1, 0"),
            ("x-ratelimit-reset", "1, 864000"),
        ],
        b"",
    );
    assert!(text.contains("retry in about 10 days"), "{text}");
    let text = failure(
        429,
        &[
            ("x-ratelimit-remaining", "0, 4000"),
            ("x-ratelimit-reset", "1, 864000"),
        ],
        b"",
    );
    assert!(text.contains("retry in about 1 second."), "{text}");
    let text = failure(429, &[], b"");
    assert!(text.contains("retry in a few seconds"), "{text}");
}

#[test]
fn retry_after_reads_each_header_form_and_ignores_the_rest() {
    let headers = |h: &[(&str, &str)]| {
        h.iter()
            .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
            .collect::<Vec<_>>()
    };
    assert_eq!(retry_after(&headers(&[("retry-after", " 7 ")])), Some(7));
    assert_eq!(
        retry_after(&headers(&[
            ("retry-after", "Wed, 21 Oct 2026 07:28:00 GMT"),
            ("x-ratelimit-reset", "3, 9")
        ])),
        Some(3)
    );
    assert_eq!(
        retry_after(&headers(&[("x-ratelimit-reset", "soon")])),
        None
    );
    assert_eq!(retry_after(&headers(&[])), None);
    assert_eq!(wait_words(0), "a second");
    assert_eq!(wait_words(90), "about 90 seconds");
    assert_eq!(wait_words(120), "about 2 minutes");
    assert_eq!(wait_words(7200), "about 2 hours");
    assert_eq!(wait_words(3 * 86_400), "about 3 days");
}

#[test]
fn a_timeout_and_other_failures_are_told_plainly() {
    let (result, _) = run(
        json!({ "query": "rust" }),
        Err("it did not finish within 12 s".into()),
    );
    assert!(
        result.is_error && result.text.contains("timed out") && result.text.contains("12 s"),
        "{}",
        result.text
    );
    let (result, _) = run(
        json!({ "query": "rust" }),
        Err("it did not answer within 10 s".into()),
    );
    assert!(
        result.is_error && result.text.contains("timed out"),
        "{}",
        result.text
    );
    let (result, _) = run(
        json!({ "query": "rust" }),
        Err("the name api.search.brave.com did not resolve".into()),
    );
    assert!(
        result.is_error
            && result.text.contains("could not be sent")
            && !result.text.contains("timed out"),
        "{}",
        result.text
    );
}

#[test]
fn the_other_statuses_are_errors_with_the_apis_words() {
    let text = failure(
        422,
        &[],
        br#"{"error":{"detail":"Invalid freshness value"}}"#,
    );
    assert!(
        text.contains("refused the query's parameters: Invalid freshness value"),
        "{text}"
    );
    let text = failure(503, &[], b"");
    assert!(text.contains("having trouble (HTTP 503)"), "{text}");
    let text = failure(404, &[], br#"{"error":{"message":"Nope"}}"#);
    assert!(text.contains("HTTP 404: Nope."), "{text}");
    let long = json!({ "error": { "message": "x".repeat(500) } }).to_string();
    assert!(failure(400, &[], long.as_bytes()).chars().count() < 300);
}

#[test]
fn no_message_carries_the_key_reference_or_its_value() {
    for status in [401u16, 403, 429, 422, 500, 404] {
        let text = failure(status, &[], b"{}");
        assert!(
            !text.contains("secret:") && !text.contains("braveApiKey"),
            "HTTP {status} leaks the reference"
        );
    }
}
