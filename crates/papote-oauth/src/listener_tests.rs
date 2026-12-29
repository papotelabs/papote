//! The listener against real connections on `127.0.0.1`: a callback of another sign-in is
//! answered `400` and the right one still ends the wait.

use crate::listener::{ExpectedState, Loopback, listen_expecting};
use papote_core::oauth::ports::{LoopbackListener, SignInRedirect};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

fn port(redirect: &SignInRedirect) -> u16 {
    redirect
        .uri
        .rsplit_once(':')
        .and_then(|(_, rest)| rest.split_once('/'))
        .and_then(|(port, _)| port.parse().ok())
        .expect("the redirect names a port")
}

/// Sends `GET /callback?<query>` and gives the status line of the reply.
async fn get(port: u16, query: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connected");
    let request = format!("GET /callback?{query} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .await
        .expect("request sent");
    let mut reply = String::new();
    stream.read_to_string(&mut reply).await.ok();
    reply.lines().next().unwrap_or_default().to_owned()
}

#[tokio::test]
async fn a_callback_of_another_state_is_refused_and_the_right_one_completes() {
    let (redirect, expected) = listen_expecting(Duration::from_secs(30)).await.unwrap();
    expected.set("the-right-state");
    let port = port(&redirect);
    assert!(
        get(port, "code=c&state=another-state")
            .await
            .contains("400")
    );
    assert!(get(port, "code=c").await.contains("400"));
    assert!(
        get(port, "code=c&state=another&state=the-right-state")
            .await
            .contains("400")
    );

    // The browser's tab, kept waiting for the sign-in's end.
    let browser = tokio::spawn(async move { get(port, "code=c&state=the-right-state").await });
    let callback = redirect.callback.await.expect("the right one completes");
    assert_eq!(callback.query, "code=c&state=the-right-state");
    (callback.answer)(Ok(()));
    assert!(browser.await.unwrap().contains("200"));
}

#[tokio::test]
async fn the_state_the_sign_in_gives_the_port_is_the_one_the_listener_expects() {
    // As the core does: the listener opens, then the state the session drew is given to it.
    let redirect = Loopback::waiting(Duration::from_secs(30))
        .listen()
        .await
        .unwrap();
    (redirect.expect_state)("the-right-state".to_owned());
    let port = port(&redirect);
    // A wrong state no longer ends the sign-in: refused, and the wait goes on.
    assert!(get(port, "code=c&state=other").await.contains("400"));
    let browser = tokio::spawn(async move { get(port, "code=c&state=the-right-state").await });
    let callback = redirect.callback.await.expect("the right state completes");
    assert_eq!(callback.query, "code=c&state=the-right-state");
    (callback.answer)(Ok(()));
    assert!(browser.await.unwrap().contains("200"));
}

#[tokio::test]
async fn without_a_state_set_a_callback_still_needs_one() {
    let (redirect, _expected) = listen_expecting(Duration::from_secs(30)).await.unwrap();
    let port = port(&redirect);
    assert!(get(port, "code=c").await.contains("400"));
    let browser = tokio::spawn(async move { get(port, "code=c&state=s").await });
    let callback = redirect.callback.await.expect("a callback with a state");
    (callback.answer)(Ok(()));
    assert!(browser.await.unwrap().contains("200"));
}

#[tokio::test]
async fn silent_connections_within_the_cap_do_not_stop_the_callback() {
    let (redirect, expected) = listen_expecting(Duration::from_secs(30)).await.unwrap();
    expected.set("s");
    let port = port(&redirect);
    // Preconnections that never send: each is read apart from the callback.
    let mut silent = Vec::new();
    for _ in 0..8 {
        silent.push(TcpStream::connect(("127.0.0.1", port)).await.unwrap());
    }
    let browser = tokio::spawn(async move { get(port, "code=c&state=s").await });
    let callback = redirect.callback.await.expect("it completes");
    (callback.answer)(Ok(()));
    drop(silent);
    assert!(browser.await.unwrap().contains("200"));
}

#[test]
fn the_expected_state_must_match_exactly_once_set() {
    let expected = ExpectedState::default();
    assert!(expected.accepts("state=x"));
    assert!(!expected.accepts("state="));
    assert!(!expected.accepts("code=c"));
    expected.set("abc");
    assert!(expected.accepts("code=c&state=abc"));
    assert!(!expected.accepts("state=abd"));
    assert!(!expected.accepts("state=abc&state=abc"));
}
