//! How a request travels: a secret only over TLS or in clear to loopback, and connecting
//! (the TLS handshake included) within the request's connect timeout.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::tests::{config, get, reports, server};
use super::*;
use crate::broker::tests::broker_with_secret;
use papote_core::plugin::sandbox::NetworkEntry;
use papote_core::plugin::secrets::SECRET_READ;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;

fn grant(scheme: NetworkScheme, host: &str, port: u16) -> NetworkEntry {
    NetworkEntry {
        scheme,
        host: host.into(),
        port,
        except: Vec::new(),
    }
}

/// Whether the broker asked the core for a secret's value.
fn read_a_secret(lines: &[String]) -> bool {
    let asked = format!(r#""method":"{SECRET_READ}""#);
    lines.iter().any(|l| l.contains(&asked))
}

/// In clear to a host off loopback, a `secret:` header (alone or after any scheme word) refuses
/// the request: the secret is never read, nothing is sent, and the refusal says why. Granting the
/// host changes nothing.
#[tokio::test]
async fn a_secret_in_clear_off_loopback_is_refused_before_it_is_read() {
    const VALUE: &str = "s3cret-value";
    let (b, captured) = broker_with_secret(VALUE);
    b.set_network(vec![
        grant(NetworkScheme::Http, "example.org", 80),
        grant(NetworkScheme::Http, "10.0.0.1", 80),
        grant(NetworkScheme::Http, "localhost.example.org", 80),
    ]);
    let headers = [
        "secret:demo/token",
        "Bearer secret:demo/token",
        "token secret:demo/token",
        "basic secret:demo/token",
    ];
    let urls = [
        "http://example.org/",
        "http://10.0.0.1/",
        "http://localhost.example.org/",
    ];
    for url in urls {
        for header in headers {
            match send_checked(&b, get(url, Some(header)), config()).await {
                Err(ErrorCode::InternalError(Some(text))) => {
                    assert!(text.starts_with(REFUSED), "{text}");
                    assert!(text.contains("only over https"), "{url} {header}: {text}");
                    assert!(text.contains("nothing was sent"), "{text}");
                }
                other => panic!("{url} {header}: {:?}", other.map(|r| r.resp.status())),
            }
        }
    }
    let all = captured.lines();
    assert!(!read_a_secret(&all), "{all:?}");
    assert!(all.iter().all(|l| !l.contains(VALUE)), "{all:?}");
    let lines = reports(&captured);
    assert_eq!(lines.len(), urls.len() * headers.len(), "{lines:?}");
    assert!(
        lines
            .iter()
            .all(|l| l.contains(r#""interface":"http""#) && l.contains(r#""outcome":"refused""#)),
        "{lines:?}"
    );
}

/// A loopback address written as such is this machine: the secret goes, in clear.
#[tokio::test]
async fn a_secret_in_clear_to_a_loopback_address_is_resolved_and_sent() {
    const VALUE: &str = "s3cret-value";
    let (port, request) = server().await;
    let (b, _captured) = broker_with_secret(VALUE);
    b.set_network(vec![grant(NetworkScheme::Http, "127.0.0.1", port)]);
    let url = format!("http://127.0.0.1:{port}/");
    let response = send_checked(&b, get(&url, Some("Bearer secret:demo/token")), config())
        .await
        .unwrap();
    assert_eq!(response.resp.status(), 200);
    drop(response);
    let request = request.await.unwrap();
    assert!(
        request.contains(&format!("authorization: Bearer {VALUE}\r\n")),
        "{request}"
    );
}

#[test]
fn only_loopback_names_and_addresses_count_as_loopback() {
    for host in [
        "localhost",
        "LOCALHOST",
        "localhost.",
        "papote-test.localhost",
        "127.0.0.1",
        "127.8.9.10",
        "[::1]",
        "::1",
        "[::ffff:127.0.0.1]",
    ] {
        assert!(loopback_host(host), "{host}");
    }
    for host in [
        "example.org",
        "localhost.example.org",
        "evillocalhost",
        "10.0.0.1",
        "192.168.1.1",
        "0.0.0.0",
        "[::]",
        "[fe80::1]",
        "[::ffff:10.0.0.1]",
        "",
    ] {
        assert!(!loopback_host(host), "{host}");
    }
}

/// A TLS server on loopback that accepts and then sends `answer` (nothing: it stalls), the
/// connection held open meanwhile.
async fn tls_peer(answer: &'static [u8]) -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        if !answer.is_empty() {
            let _ = s.write_all(answer).await;
            let _ = s.shutdown().await;
        }
        tokio::time::sleep(Duration::from_secs(30)).await;
        drop(s);
    });
    port
}

fn tls_within(connect: Duration) -> OutgoingRequestConfig {
    OutgoingRequestConfig {
        use_tls: true,
        connect_timeout: connect,
        ..config()
    }
}

/// A peer that never answers the TLS handshake ends the request as a connection timeout once
/// the connect budget is spent, not at the first byte's or never.
#[tokio::test]
async fn a_stalled_tls_handshake_ends_as_a_connection_timeout() {
    let port = tls_peer(b"").await;
    let (b, captured) = broker_with_secret("unused");
    b.set_network(vec![grant(NetworkScheme::Https, "127.0.0.1", port)]);
    let url = format!("https://127.0.0.1:{port}/");
    let sent = tokio::time::timeout(
        Duration::from_secs(10),
        send_checked(&b, get(&url, None), tls_within(Duration::from_millis(300))),
    )
    .await
    .unwrap_or_else(|_| panic!("the connect budget did not bound the TLS handshake"))
    .map(|r| r.resp.status());
    assert!(
        matches!(sent, Err(ErrorCode::ConnectionTimeout)),
        "{sent:?}"
    );
    let lines = reports(&captured);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains(r#""outcome":"failed""#) && lines[0].contains("TLS handshake"),
        "{}",
        lines[0]
    );
}

/// A peer that answers the handshake with something that is not TLS is a TLS protocol error,
/// as before the budget.
#[tokio::test]
async fn a_peer_that_does_not_speak_tls_is_a_tls_protocol_error() {
    let port = tls_peer(b"HTTP/1.1 400 Bad Request\r\ncontent-length: 0\r\n\r\n").await;
    let (b, _captured) = broker_with_secret("unused");
    b.set_network(vec![grant(NetworkScheme::Https, "127.0.0.1", port)]);
    let url = format!("https://127.0.0.1:{port}/");
    let sent = send_checked(&b, get(&url, None), tls_within(Duration::from_secs(10)))
        .await
        .map(|r| r.resp.status());
    assert!(matches!(sent, Err(ErrorCode::TlsProtocolError)), "{sent:?}");
}
