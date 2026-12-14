// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::broker::tests::{broker, broker_with_secret};
use crate::state::Captured;
use http_body_util::Empty;
use papote_core::plugin::sandbox::NetworkEntry;
use std::collections::VecDeque;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// A server on loopback that answers one request with `hello` and hands back what it read: the
/// head, and the body its `content-length` announces.
pub(super) async fn server() -> (u16, tokio::sync::oneshot::Receiver<String>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        let mut buf = [0u8; 1024];
        while !whole(&request) {
            let n = s.read(&mut buf).await.unwrap();
            if n == 0 {
                break;
            }
            request.extend_from_slice(&buf[..n]);
        }
        s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello")
            .await
            .unwrap();
        let _ = tx.send(String::from_utf8_lossy(&request).into_owned());
    });
    (port, rx)
}

/// Whether `request` holds its head and the body its `content-length` announces (none: no body).
fn whole(request: &[u8]) -> bool {
    let text = String::from_utf8_lossy(request);
    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        return false;
    };
    let length = head
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
        .unwrap_or(0);
    body.len() >= length
}

fn entry(port: u16) -> NetworkEntry {
    NetworkEntry {
        scheme: NetworkScheme::Http,
        host: "localhost".into(),
        port,
        except: Vec::new(),
    }
}

fn granted(port: u16) -> (Arc<Broker>, Captured) {
    let (b, captured) = broker(vec![]);
    b.set_network(vec![entry(port)]);
    (b, captured)
}

/// The `activity` reports among the captured lines.
pub(super) fn reports(captured: &Captured) -> Vec<String> {
    let mut lines = captured.lines();
    lines.retain(|l| l.contains(r#""method":"activity""#));
    lines
}

/// A request body as the component's reaches the runner: frames, their size not known ahead.
struct Streamed(VecDeque<Bytes>);

impl Body for Streamed {
    type Data = Bytes;
    type Error = ErrorCode;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, ErrorCode>>> {
        Poll::Ready(self.0.pop_front().map(|data| Ok(Frame::data(data))))
    }
}

/// A POST of `body`, frame by frame, with its length as the SDK sends it.
fn post(url: &str, headers: &[(&str, &str)], body: &[&str]) -> hyper::Request<HyperOutgoingBody> {
    let length: usize = body.iter().map(|frame| frame.len()).sum();
    let mut builder = hyper::Request::post(url).header("content-length", length);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let frames = body
        .iter()
        .map(|frame| Bytes::copy_from_slice(frame.as_bytes()))
        .collect();
    builder.body(Streamed(frames).boxed()).unwrap()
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

pub(super) fn config() -> OutgoingRequestConfig {
    OutgoingRequestConfig {
        use_tls: false,
        connect_timeout: Duration::from_secs(10),
        first_byte_timeout: Duration::from_secs(10),
        between_bytes_timeout: Duration::from_secs(10),
    }
}

pub(super) fn get(url: &str, header: Option<&str>) -> hyper::Request<HyperOutgoingBody> {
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

/// A POST goes out as the component built it: its method, its headers and its body, framed by
/// the `content-length` it gave rather than in chunks.
#[tokio::test]
async fn a_post_goes_out_with_its_method_and_its_body() {
    let (port, request) = server().await;
    let (b, captured) = granted(port);
    let url = format!("http://localhost:{port}/repos/acme/app/pulls");
    let body = [r#"{"title":"Fix","#, r#""base":"main"}"#];
    let headers = [("content-type", "application/json")];
    let response = send_checked(&b, post(&url, &headers, &body), config())
        .await
        .unwrap();
    assert_eq!(response.resp.status(), 200);
    drop(response);
    let request = request.await.unwrap();
    assert!(
        request.starts_with("POST /repos/acme/app/pulls HTTP/1.1\r\n"),
        "{request}"
    );
    assert!(
        request.contains("content-type: application/json\r\n"),
        "{request}"
    );
    assert!(request.contains("content-length: 29\r\n"), "{request}");
    assert!(!request.contains("transfer-encoding"), "{request}");
    assert!(
        request.ends_with("\r\n\r\n{\"title\":\"Fix\",\"base\":\"main\"}"),
        "{request}"
    );
    let lines = reports(&captured);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains(r#""outcome":"allowed""#), "{}", lines[0]);
}

/// `Bearer secret:<plugin>/<id>`: the word stays, the reference becomes the value, and the value
/// is in no report. A word that is no known scheme leaves the value as written, nothing read.
#[tokio::test]
async fn a_secret_after_a_scheme_word_is_resolved_and_shown_nowhere() {
    const VALUE: &str = "s3cret-value";
    let (port, request) = server().await;
    let (b, captured) = broker_with_secret(VALUE);
    b.set_network(vec![entry(port)]);
    let url = format!("http://localhost:{port}/repos/acme/app/pulls");
    let headers = [
        ("authorization", "Bearer secret:demo/token"),
        ("x-api-key", "secret:demo/token"),
        ("x-other", "Digest secret:demo/token"),
    ];
    let response = send_checked(&b, post(&url, &headers, &["{}"]), config())
        .await
        .unwrap();
    assert_eq!(response.resp.status(), 200);
    drop(response);
    let request = request.await.unwrap();
    assert!(
        request.contains(&format!("authorization: Bearer {VALUE}\r\n")),
        "{request}"
    );
    assert!(
        request.contains(&format!("x-api-key: {VALUE}\r\n")),
        "{request}"
    );
    assert!(
        request.contains("x-other: Digest secret:demo/token\r\n"),
        "{request}"
    );
    let all = captured.lines();
    assert!(all.iter().all(|l| !l.contains(VALUE)), "{all:?}");
    // Two reads of the secret, then the request.
    let lines = reports(&captured);
    assert_eq!(lines.len(), 3, "{lines:?}");
    let read = lines
        .iter()
        .filter(|l| l.contains(r#""interface":"secrets""#))
        .count();
    assert_eq!(read, 2, "{lines:?}");
    assert!(
        lines.iter().all(|l| l.contains(r#""outcome":"allowed""#)),
        "{lines:?}"
    );
}

/// A secret with a line break in it would end the header: the request fails before anything is
/// sent, and neither the error nor the report holds the value.
#[tokio::test]
async fn a_secret_that_cannot_be_a_header_fails_the_request_without_showing_it() {
    let (b, captured) = broker_with_secret("s3cret\r\nx-injected: 1");
    b.set_network(vec![entry(9)]);
    let request = get("http://localhost:9/", Some("Bearer secret:demo/token"));
    let sent = send_checked(&b, request, config())
        .await
        .map(|r| r.resp.status());
    assert!(
        matches!(sent, Err(ErrorCode::HttpRequestHeaderSize(None))),
        "{sent:?}"
    );
    let all = captured.lines();
    assert!(
        all.iter()
            .all(|l| !l.contains("s3cret") && !l.contains("x-injected")),
        "{all:?}"
    );
    let lines = reports(&captured);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(
        lines[1].contains(r#""outcome":"failed""#)
            && lines[1].contains("a secret is not a valid header value"),
        "{}",
        lines[1]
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
        ("http://localhost:9/", Some("Bearer secret:other/token")),
        ("http://localhost:9/", Some("Bearer secret:demo/a/b")),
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
    // One line per refusal: the four secrets are reported as secrets refused, not again as
    // requests refused.
    assert_eq!(lines.len(), 7, "{lines:?}");
    let secrets = lines
        .iter()
        .filter(|l| l.contains(r#""interface":"secrets""#))
        .count();
    assert_eq!(secrets, 4, "{lines:?}");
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
