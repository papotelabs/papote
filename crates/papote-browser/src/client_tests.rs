use super::*;
use crate::test_pipe::{client, sent, write};

#[tokio::test]
async fn answers_reach_their_callers_by_id_in_any_order() {
    let (client, mut reads, mut writes, _pumps) = client();
    let first = tokio::spawn({
        let client = client.clone();
        async move { client.call(None, "A.one", json!({}), CALL_TIMEOUT).await }
    });
    let a = sent(&mut reads).await;
    let second = tokio::spawn({
        let client = client.clone();
        async move {
            client
                .call(Some("S1"), "B.two", json!({ "x": 1 }), CALL_TIMEOUT)
                .await
        }
    });
    let b = sent(&mut reads).await;
    assert_eq!(a["method"], "A.one");
    assert!(a.get("sessionId").is_none());
    assert_eq!(b["sessionId"], "S1");
    assert_eq!(b["params"]["x"], 1);
    assert_ne!(a["id"], b["id"]);

    write(
        &mut writes,
        json!({ "id": b["id"], "error": { "code": -32000, "message": "no" } }),
    )
    .await;
    write(
        &mut writes,
        json!({ "id": a["id"], "result": { "ok": true } }),
    )
    .await;
    assert_eq!(first.await.expect("joined"), Ok(json!({ "ok": true })));
    assert_eq!(
        second.await.expect("joined"),
        Err(CdpError::Protocol {
            method: "B.two".into(),
            message: "no".into()
        })
    );
}

#[tokio::test]
async fn events_reach_their_session_until_it_is_detached() {
    let (client, _reads, mut writes, _pumps) = client();
    let mut events = client.events("S1");
    let mut other = client.events("S2");
    write(
        &mut writes,
        json!({ "method": "Page.x", "params": { "n": 1 }, "sessionId": "S1" }),
    )
    .await;
    write(
        &mut writes,
        json!({ "method": "Page.y", "params": {}, "sessionId": "S2" }),
    )
    .await;
    let event = events.recv().await.expect("an event");
    assert_eq!(
        (event.method.as_str(), &event.params),
        ("Page.x", &json!({ "n": 1 }))
    );
    assert_eq!(other.recv().await.expect("an event").method, "Page.y");

    assert!(client.attached("S1"));
    write(
        &mut writes,
        json!({ "method": "Target.detachedFromTarget", "params": { "sessionId": "S1" } }),
    )
    .await;
    assert!(events.recv().await.is_none(), "the stream ends");
    assert!(!client.attached("S1"));
    assert!(client.attached("S2"));
}

#[tokio::test]
async fn a_childs_detach_on_its_parents_session_ends_the_child() {
    let (client, _reads, mut writes, _pumps) = client();
    let mut parent = client.events("PAGE");
    let mut child = client.events("FRAME");
    // Flattened: a frame's detach arrives on the page's session, naming the frame's.
    write(
        &mut writes,
        json!({ "method": "Target.detachedFromTarget", "sessionId": "PAGE",
                "params": { "sessionId": "FRAME", "targetId": "T" } }),
    )
    .await;
    assert!(child.recv().await.is_none(), "the child's stream ends");
    assert!(!client.attached("FRAME"));
    let told = parent.recv().await.expect("the page is told");
    assert_eq!(told.method, "Target.detachedFromTarget");
    assert!(client.attached("PAGE"));
}

#[tokio::test]
async fn a_closed_channel_fails_what_waits_and_what_comes() {
    let (client, mut reads, writes, _pumps) = client();
    let waiting = tokio::spawn({
        let client = client.clone();
        async move { client.call(None, "A.one", json!({}), CALL_TIMEOUT).await }
    });
    let mut events = client.events("S1");
    sent(&mut reads).await;
    // The browser ends: both halves of its end go.
    drop((reads, writes));
    assert_eq!(waiting.await.expect("joined"), Err(CdpError::Closed));
    assert!(events.recv().await.is_none());
    assert!(client.is_closed());
    assert_eq!(
        client.call(None, "A.two", json!({}), CALL_TIMEOUT).await,
        Err(CdpError::Closed)
    );
}

#[tokio::test]
async fn a_call_gives_up_after_its_timeout() {
    let (client, _reads, _writes, _pumps) = client();
    let answer = client
        .call(None, "A.slow", json!({}), Duration::from_millis(50))
        .await;
    assert!(matches!(answer, Err(CdpError::Timeout { method, .. }) if method == "A.slow"));
}

#[tokio::test]
async fn a_call_gives_up_after_its_timeout_when_the_browser_reads_nothing() {
    // The browser stops reading: its pipe fills, then the queue, and a send waits.
    let (client, _reads, _writes, _pumps) = client();
    let big = "x".repeat(4096);
    for _ in 0..400 {
        let (client, big) = (client.clone(), big.clone());
        tokio::spawn(async move {
            client
                .call(None, "A.fill", json!({ "x": big }), CALL_TIMEOUT)
                .await
        });
    }
    tokio::time::sleep(Duration::from_millis(50)).await;
    let late = client.call(None, "A.late", json!({}), Duration::from_millis(100));
    let answer = tokio::time::timeout(Duration::from_secs(5), late).await;
    assert!(
        matches!(&answer, Ok(Err(CdpError::Timeout { method, .. })) if method == "A.late"),
        "{answer:?}"
    );
}
