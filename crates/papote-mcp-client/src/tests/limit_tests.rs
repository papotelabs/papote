//! Sizes, times, the calls' turnstile and cancel, against a fake legacy server.

use super::server::{Answer, FakeServer};
use super::*;
use papote_core::link::McpClient;

fn is_cancel_of(seen: &Seen, id: &Value) -> bool {
    seen.method() == "notifications/cancelled" && seen.body["params"]["requestId"] == *id
}

#[tokio::test]
async fn a_call_out_of_time_is_cancelled_on_the_server() {
    let server = FakeServer::start(legacy_server("2025-06-18", |_| Answer::Hang)).await;
    let client = client();
    let link = local_link(&server.url);
    let limit = Duration::from_millis(300);
    let e = client
        .call_tool(&link, "slow", &json!({}), limit)
        .await
        .unwrap_err();
    assert_eq!(e.to_string(), "did not answer in 300 ms");
    let call = server
        .wait_for(|s| s.method() == "tools/call")
        .await
        .unwrap();
    let id = call.body["id"].clone();
    let cancel = server.wait_for(|s| is_cancel_of(s, &id)).await;
    let cancel = cancel.expect("notifications/cancelled for the call");
    assert_eq!(cancel.header("mcp-session-id"), Some("s1"));
}

#[tokio::test]
async fn a_dropped_call_is_cancelled_on_the_server() {
    let server = FakeServer::start(legacy_server("2025-06-18", |_| Answer::Hang)).await;
    let client = Arc::new(client());
    let link = local_link(&server.url);
    let calling = {
        let (client, link) = (client.clone(), link.clone());
        tokio::spawn(async move {
            let limit = Duration::from_secs(30);
            client.call_tool(&link, "slow", &json!({}), limit).await
        })
    };
    let call = server
        .wait_for(|s| s.method() == "tools/call")
        .await
        .unwrap();
    calling.abort();
    let id = call.body["id"].clone();
    assert!(server.wait_for(|s| is_cancel_of(s, &id)).await.is_some());
}

#[tokio::test]
async fn a_list_out_of_time_fails_within_the_exchange_limit() {
    let server = FakeServer::start(legacy_server("2025-06-18", |_| Answer::Hang)).await;
    let e = client()
        .list_tools(&local_link(&server.url), None)
        .await
        .unwrap_err();
    assert_eq!(e.to_string(), "did not answer in 400 ms");
}

#[tokio::test]
async fn a_stream_that_keeps_talking_still_ends_at_its_deadline() {
    // `Hang` sends comments for ever: never idle, never answering.
    let server = FakeServer::start(legacy_server("2025-06-18", |_| Answer::Hang)).await;
    let client = HttpMcpClient::with_limits(
        Limits {
            exchange: Duration::from_secs(30),
            stream: Duration::from_millis(300),
            ..limits()
        },
        no_secrets(),
    );
    let e = client
        .list_tools(&local_link(&server.url), None)
        .await
        .unwrap_err();
    assert_eq!(e.to_string(), "did not answer in 300 ms");
}

#[tokio::test]
async fn a_body_or_an_event_over_the_limit_fails() {
    let big = "x".repeat(2048);
    let server = FakeServer::start(legacy_server("2025-06-18", move |s| {
        let content = text(&big);
        if s.method() == "tools/list" {
            result(s, content)
        } else {
            Answer::Sse(vec![response(s, content)])
        }
    }))
    .await;
    let client = HttpMcpClient::with_limits(
        Limits {
            max_body: 1024,
            ..limits()
        },
        no_secrets(),
    );
    let link = local_link(&server.url);
    let e = client.list_tools(&link, None).await.unwrap_err();
    assert!(
        e.to_string().starts_with("the server's answer is over"),
        "{e}"
    );
    let limit = Duration::from_secs(5);
    let e = client
        .call_tool(&link, "a", &json!({}), limit)
        .await
        .unwrap_err();
    assert!(
        e.to_string().starts_with("the server's answer is over"),
        "{e}"
    );
}

#[tokio::test]
async fn at_most_the_limit_of_calls_run_at_once() {
    let server = FakeServer::start(legacy_server("2025-06-18", |s| {
        Answer::Later(Duration::from_millis(150), Box::new(result(s, text("ok"))))
    }))
    .await;
    let client = Arc::new(HttpMcpClient::with_limits(
        Limits {
            calls_per_link: 2,
            ..limits()
        },
        no_secrets(),
    ));
    let link = local_link(&server.url);
    client.list_tools(&link, None).await.unwrap();
    let calls = (0..5).map(|_| {
        let (client, link) = (client.clone(), link.clone());
        tokio::spawn(async move {
            let limit = Duration::from_secs(5);
            client.call_tool(&link, "a", &json!({}), limit).await
        })
    });
    for call in calls.collect::<Vec<_>>() {
        assert_eq!(call.await.unwrap().unwrap(), text("ok"));
    }
    assert_eq!(server.most_busy(), 2);
    assert!(server.idle());
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    let server = FakeServer::start(|_| {
        let to = vec![("location", "http://10.0.0.1/mcp".to_owned())];
        Answer::Raw(307, "text/plain", Vec::new(), to)
    })
    .await;
    let e = client().probe(&local_link(&server.url)).await.unwrap_err();
    assert_eq!(
        e.to_string(),
        "the server redirected (307) to http://10.0.0.1/mcp: Papote follows no redirect, so \
         change the link's address"
    );
    assert_eq!(server.seen().len(), 1);
}
