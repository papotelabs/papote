// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::broker::tests::broker;
use crate::state::Captured;
use http_body_util::Empty;
use papote_core::plugin::sandbox::NetworkEntry;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// A server on loopback that answers one request with `hello` and hands back the head it read.
async fn server() -> (u16, tokio::sync::oneshot::Receiver<String>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        let mut head = Vec::new();
        let mut buf = [0u8; 1024];
        while !head.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = s.read(&mut buf).await.unwrap();
            if n == 0 {
                break;
            }
            head.extend_from_slice(&buf[..n]);
        }
        s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello")
            .await
            .unwrap();
        let _ = tx.send(String::from_utf8_lossy(&head).into_owned());
    });
    (port, rx)
}

fn granted(port: u16) -> (Arc<Broker>, Captured) {
    let (b, captured) = broker(vec![]);
    b.set_network(vec![NetworkEntry {
        scheme: NetworkScheme::Http,
        host: "localhost".into(),
        port,
        except: Vec::new(),
    }]);
    (b, captured)
}

/// A refusal's text, or a panic naming what came instead.
async fn refusal(b: &Arc<Broker>, url: &str) -> String {
    match send_checked(b, get(url, None), config()).await {
        Err(ErrorCode::InternalError(Some(text))) if text.starts_with(REFUSED) => text,
        other => panic!("{url}: {:?}", other.map(|r| r.resp.status())),
    }
}

/// A `*.` entry lets every hop to a host under its domain through the allowlist, and refuses a
/// sibling domain and a name that only contains the domain, before any lookup.
#[tokio::test]
async fn a_wildcard_entry_admits_hosts_under_its_domain_and_refuses_lookalikes() {
    let (b, _captured) = broker(vec![]);
    let wildcard = |host: &str, port: u16| NetworkEntry {
        scheme: NetworkScheme::Http,
        host: host.into(),
        port,
        except: Vec::new(),
    };
    b.set_network(vec![wildcard("*.githubusercontent.com", 80)]);
    for url in [
        "http://evilgithubusercontent.com/",
        "http://githubusercontent.com.evil.net/",
        "http://githubusercontent.com/",
        "http://x.actions.githubusercontent.com:8080/",
    ] {
        let text = refusal(&b, url).await;
        assert!(
            text.contains("is not in the plugin's network grant"),
            "{url}: {text}"
        );
    }
    // Admitted: past the allowlist to the lookup, where a name under `localhost` resolves to
    // loopback (RFC 6761) and the private-address rule refuses it instead.
    const NAME: &str = "papote-test.localhost";
    let (port, _head) = server().await;
    if tokio::net::lookup_host((NAME, port)).await.is_err() {
        eprintln!("this resolver does not answer {NAME} (RFC 6761): admission not checked");
        return;
    }
    b.set_network(vec![wildcard("*.localhost", port)]);
    let text = refusal(&b, &format!("http://{NAME}:{port}/")).await;
    assert!(
        text.contains("loopback"),
        "admitted, then refused by address: {text}"
    );
}

fn config() -> OutgoingRequestConfig {
    OutgoingRequestConfig {
        use_tls: false,
        connect_timeout: Duration::from_secs(10),
        first_byte_timeout: Duration::from_secs(10),
        between_bytes_timeout: Duration::from_secs(10),
    }
}

fn get(url: &str, header: Option<&str>) -> hyper::Request<HyperOutgoingBody> {
    let mut builder = hyper::Request::get(url);
    if let Some(value) = header {
        builder = builder.header("authorization", value);
    }
    let body = Empty::<Bytes>::new()
        .map_err(|never| match never {})
        .boxed();
    builder.body(body).unwrap()
}

#[tokio::test]
async fn a_granted_request_goes_to_the_checked_address_and_is_counted() {
    let (port, head) = server().await;
    let (b, captured) = granted(port);
    let url = format!("http://localhost:{port}/x?token=1");
    let response = send_checked(&b, get(&url, Some("Bearer plain")), config())
        .await
        .unwrap();
    assert_eq!(response.resp.status(), 200);
    let body = response
        .resp
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes();
    assert_eq!(&body[..], b"hello");
    let head = head.await.unwrap();
    assert!(head.starts_with("GET /x?token=1 HTTP/1.1\r\n"), "{head}");
    assert!(head.contains("Bearer plain"), "{head}");
    let lines = captured.lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains(r#""outcome":"allowed""#), "{}", lines[0]);
    assert!(lines[0].contains(r#""bytes":5"#), "{}", lines[0]);
    assert!(
        lines[0].contains(&format!("http://localhost:{port}/x\"")),
        "no query in the report: {}",
        lines[0]
    );
}

#[tokio::test]
async fn a_request_not_granted_is_refused_readably() {
    let (b, captured) = granted(9);
    let cases = [
        ("http://localhost:10/", None),
        ("http://example.org/", None),
        ("http://localhost:9/", Some("secret:other/token")),
        ("http://localhost:9/", Some("secret:demo/undeclared")),
    ];
    for (url, header) in cases {
        let refused = send_checked(&b, get(url, header), config()).await;
        match refused {
            Err(ErrorCode::InternalError(Some(text))) => {
                assert!(text.starts_with(REFUSED), "{text}")
            }
            other => panic!("{url} {header:?}: {:?}", other.map(|r| r.resp.status())),
        }
    }
    // HTTPS to a host granted only in clear.
    let tls = OutgoingRequestConfig {
        use_tls: true,
        ..config()
    };
    assert!(
        send_checked(&b, get("https://localhost:9/", None), tls)
            .await
            .is_err()
    );
    let lines = captured.lines();
    // One line per refusal: the two secrets are reported as secrets refused, not again as
    // requests refused.
    assert_eq!(lines.len(), 5, "{lines:?}");
    let secrets = lines
        .iter()
        .filter(|l| l.contains(r#""interface":"secrets""#))
        .count();
    assert_eq!(secrets, 2, "{lines:?}");
    assert!(
        lines.iter().all(|l| l.contains(r#""outcome":"refused""#)),
        "{lines:?}"
    );
}

/// A granted name that resolves to an internal address is refused, not failed: only
/// `localhost` or the address itself may lead inside. A subdomain of `localhost` resolves to
/// loopback on resolvers that follow RFC 6761 (Windows, systemd-resolved), with no DNS server.
#[tokio::test]
async fn a_granted_name_resolving_inside_is_refused_and_reported() {
    const NAME: &str = "papote-test.localhost";
    let (port, _head) = server().await;
    if tokio::net::lookup_host((NAME, port)).await.is_err() {
        eprintln!("this resolver does not answer {NAME} (RFC 6761): nothing to check here");
        return;
    }
    let (b, captured) = broker(vec![]);
    b.set_network(vec![NetworkEntry {
        scheme: NetworkScheme::Http,
        host: NAME.into(),
        port,
        except: Vec::new(),
    }]);
    let url = format!("http://{NAME}:{port}/");
    match send_checked(&b, get(&url, None), config()).await {
        Err(ErrorCode::InternalError(Some(text))) => {
            assert!(text.starts_with(REFUSED), "{text}");
            assert!(text.contains("loopback"), "{text}");
        }
        other => panic!("{:?}", other.map(|r| r.resp.status())),
    }
    let lines = captured.lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains(r#""outcome":"refused""#), "{}", lines[0]);
}

#[test]
fn the_tls_configuration_is_built_once() {
    let first = tls_config().unwrap();
    let again = tls_config().unwrap();
    assert!(Arc::ptr_eq(&first, &again));
}
