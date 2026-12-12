//! The sign-in's loopback listener over real sockets: it answers only `GET /callback` with its
//! own `Host`, takes one callback and closes, tells the browser how the sign-in ended, is not
//! held up by a silent connection, and ends on cancel or on its time.

use crate::oauth::listener::listen;
use papote_core::link::ports::{SignInEnd, SignInRedirect};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

fn port_of(redirect: &SignInRedirect) -> u16 {
    let url = url::Url::parse(&redirect.uri).unwrap();
    assert_eq!(url.host_str(), Some("127.0.0.1"));
    assert_eq!(url.path(), "/callback");
    url.port().unwrap()
}

/// Sends `GET <target>` with `host` and reads the whole answer.
async fn get(port: u16, target: &str, host: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let request = format!("GET {target} HTTP/1.1\r\nHost: {host}\r\nAccept: */*\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).await.unwrap();
    reply
}

/// Whether a new connection to `port` is refused (bounded: Windows retries a refused SYN).
async fn refused(port: u16) -> bool {
    let connect = TcpStream::connect(("127.0.0.1", port));
    match tokio::time::timeout(Duration::from_secs(10), connect).await {
        Ok(Err(_)) => true,
        Ok(Ok(mut stream)) => {
            // Accepted by the OS backlog but never served: it closes with nothing to read.
            let mut buf = [0u8; 16];
            matches!(
                tokio::time::timeout(Duration::from_secs(2), stream.read(&mut buf)).await,
                Ok(Ok(0) | Err(_))
            )
        }
        Err(_) => false,
    }
}

#[tokio::test]
async fn it_takes_one_callback_with_its_host_and_then_closes() {
    let redirect = listen(Duration::from_secs(30)).await.unwrap();
    let port = port_of(&redirect);
    let host = format!("127.0.0.1:{port}");

    let other = get(port, "/favicon.ico", &host).await;
    assert!(other.starts_with("HTTP/1.1 404"), "{other}");
    let wrong_host = get(
        port,
        "/callback?code=c&state=s",
        &format!("localhost:{port}"),
    )
    .await;
    assert!(wrong_host.starts_with("HTTP/1.1 400"), "{wrong_host}");

    // A silent connection, as a browser's preconnection, holds nothing up.
    let _silent = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let browser = tokio::spawn({
        let host = host.clone();
        async move { get(port, "/callback?code=c-1&state=s-1", &host).await }
    });
    let callback = redirect.callback.await.unwrap();
    assert_eq!(callback.query, "code=c-1&state=s-1");
    (callback.answer)(Ok(()));
    let page = browser.await.unwrap();
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    assert!(page.contains("You are signed in to Papote. You can close this tab."));
    assert!(refused(port).await, "a second callback finds nothing");
}

#[tokio::test]
async fn the_browser_is_told_why_without_the_code() {
    let redirect = listen(Duration::from_secs(30)).await.unwrap();
    let port = port_of(&redirect);
    let host = format!("127.0.0.1:{port}");
    let browser =
        tokio::spawn(async move { get(port, "/callback?code=code-123456&state=st", &host).await });
    let callback = redirect.callback.await.unwrap();
    (callback.answer)(Err("the token endpoint refused code-123456".into()));
    let page = browser.await.unwrap();
    assert!(!page.contains("code-123456"), "{page}");
    assert!(page.contains("The sign-in failed: the token endpoint refused ‹hidden›. Go back"));
}

#[tokio::test]
async fn cancel_and_time_end_the_wait_and_close_the_port() {
    let redirect = listen(Duration::from_secs(30)).await.unwrap();
    let port = port_of(&redirect);
    (redirect.cancel)();
    assert_eq!(redirect.callback.await.err(), Some(SignInEnd::Cancelled));
    assert!(refused(port).await);

    let redirect = listen(Duration::from_millis(200)).await.unwrap();
    let port = port_of(&redirect);
    assert_eq!(redirect.callback.await.err(), Some(SignInEnd::TimedOut));
    assert!(refused(port).await);
}
