use super::*;
use serde_json::json;
use std::sync::Arc;

#[test]
fn an_announced_call_copies_its_borrowed_parts() {
    let input = json!({"path": "a"});
    let call = Announced::new("a1", "files__read", &input);
    assert_eq!(call.id, "a1");
    assert_eq!(call.name, "files__read");
    assert_eq!(call.input, input);
}

#[test]
fn a_call_takes_the_oldest_announced_call_with_its_arguments_else_its_tool() {
    let seen = Seen::default();
    seen.add("a1", "files__read", &json!({"path": "a"}));
    seen.add("b1", "files__read", &json!({"path": "b"}));
    seen.add("s1", "git__status", &Value::Null);
    assert_eq!(
        seen.take("files__read", &json!({"path": "b"})).as_deref(),
        Some("b1")
    );
    assert_eq!(seen.take("git__status", &json!({})).as_deref(), Some("s1"));
    // Arguments the CLI reshaped: the oldest call of the tool.
    assert_eq!(
        seen.take("files__read", &json!({"path": "c"})).as_deref(),
        Some("a1")
    );
    assert_eq!(
        seen.take("files__read", &json!({"path": "a"})),
        None,
        "each is taken once"
    );
}

#[tokio::test(start_paused = true)]
async fn a_claim_waits_for_the_call_to_be_announced_then_gives_up() {
    let seen = Arc::new(Seen::default());
    let waiting = {
        let seen = seen.clone();
        tokio::spawn(async move {
            seen.claim("git__status", &Value::Null, Duration::from_secs(5))
                .await
        })
    };
    tokio::task::yield_now().await;
    seen.add("s1", "git__status", &Value::Null);
    assert_eq!(waiting.await.unwrap().as_deref(), Some("s1"));
    // Nothing announced: the paused clock jumps to the limit.
    let none = seen
        .claim("git__status", &Value::Null, Duration::from_secs(5))
        .await;
    assert_eq!(none, None);
}
