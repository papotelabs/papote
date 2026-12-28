//! The real dial against fake push services on this machine: what is sent, a redirect not
//! followed, a hung service given up on at the deadline, a name resolving to a private address
//! refused, and `Retry-After` read.

use super::*;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const LOCAL: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

/// A service answering every request with `answer` (a whole HTTP response), or never when
/// `None`; what it received, head and body, and how many connections it took.
struct Service {
    addr: SocketAddr,
    got: Arc<tokio::sync::Mutex<Vec<Vec<u8>>>>,
    connections: Arc<AtomicUsize>,
}

async fn service(answer: Option<&'static str>) -> Service {
    let listener = TcpListener::bind((LOCAL, 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let got: Arc<tokio::sync::Mutex<Vec<Vec<u8>>>> = Arc::default();
    let connections = Arc::new(AtomicUsize::new(0));
    let (into, count) = (got.clone(), connections.clone());
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            count.fetch_add(1, Ordering::SeqCst);
            let into = into.clone();
            tokio::spawn(async move {
                let request = read_request(&mut socket).await;
                into.lock().await.push(request);
                match answer {
                    Some(text) => {
                        let _ = socket.write_all(text.as_bytes()).await;
                    }
                    None => std::future::pending::<()>().await,
                }
            });
        }
    });
    Service {
        addr,
        got,
        connections,
    }
}

/// A request's head and its body (by `Content-Length`).
async fn read_request(socket: &mut tokio::net::TcpStream) -> Vec<u8> {
    let mut all = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = socket.read(&mut buf).await.unwrap_or(0);
        if n == 0 {
            return all;
        }
        all.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&all).to_lowercase();
        if let Some(end) = text.find("\r\n\r\n") {
            let length = text[..end]
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .and_then(|v| v.trim().parse::<usize>().ok())
                .unwrap_or(0);
            if all.len() >= end + 4 + length {
                return all;
            }
        }
    }
}

fn request(url: &str) -> PushRequest {
    PushRequest {
        url: Url::parse(url).unwrap(),
        authorization: "vapid t=a.b.c, k=d".into(),
        ttl: 60,
        urgency: "high",
        body: vec![7; 100],
    }
}

fn dial(deadline: Duration) -> HttpTransport {
    HttpTransport::new(Some(LOCAL), Duration::from_secs(5), deadline).unwrap()
}

#[tokio::test]
async fn a_push_is_posted_with_its_headers_and_body() {
    let s = service(Some("HTTP/1.1 201 Created\r\nContent-Length: 0\r\n\r\n")).await;
    let url = format!("http://{}/push/abc", s.addr);
    let reply = dial(Duration::from_secs(10)).post(request(&url)).await;
    assert_eq!(
        reply,
        Reply::Status {
            code: 201,
            retry_after: None
        }
    );
    let got = s.got.lock().await;
    let text = String::from_utf8_lossy(&got[0]).to_lowercase();
    assert!(text.starts_with("post /push/abc http/1.1"));
    for header in [
        "ttl: 60",
        "urgency: high",
        "content-encoding: aes128gcm",
        "content-type: application/octet-stream",
        "authorization: vapid t=a.b.c, k=d",
        "content-length: 100",
    ] {
        assert!(text.contains(header), "{header}");
    }
}

#[tokio::test]
async fn a_redirect_is_answered_not_followed() {
    let elsewhere = service(Some("HTTP/1.1 201 Created\r\nContent-Length: 0\r\n\r\n")).await;
    let answer: &'static str = Box::leak(
        format!(
            "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{}/x\r\nContent-Length: 0\r\n\r\n",
            elsewhere.addr
        )
        .into_boxed_str(),
    );
    let s = service(Some(answer)).await;
    let reply = dial(Duration::from_secs(10))
        .post(request(&format!("http://{}/push", s.addr)))
        .await;
    assert_eq!(
        reply,
        Reply::Status {
            code: 307,
            retry_after: None
        }
    );
    assert_eq!(elsewhere.connections.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_hung_service_is_given_up_on_at_the_deadline() {
    let s = service(None).await;
    let reply = dial(Duration::from_millis(300))
        .post(request(&format!("http://{}/push", s.addr)))
        .await;
    assert_eq!(reply, Reply::Failed);
    assert_eq!(s.connections.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_name_that_resolves_to_a_private_address_is_refused_before_connecting() {
    let s = service(Some("HTTP/1.1 201 Created\r\nContent-Length: 0\r\n\r\n")).await;
    let strict = HttpTransport::new(None, Duration::from_secs(5), Duration::from_secs(10)).unwrap();
    let url = format!("http://localhost:{}/push", s.addr.port());
    assert_eq!(strict.post(request(&url)).await, Reply::Refused);
    assert_eq!(s.connections.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn retry_after_is_read_in_seconds_only() {
    let s = service(Some(
        "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 7\r\nContent-Length: 0\r\n\r\n",
    ))
    .await;
    let reply = dial(Duration::from_secs(10))
        .post(request(&format!("http://{}/push", s.addr)))
        .await;
    assert_eq!(
        reply,
        Reply::Status {
            code: 429,
            retry_after: Some(Duration::from_secs(7))
        }
    );
    let date = HeaderValue::from_static("Wed, 21 Oct 2015 07:28:00 GMT");
    assert_eq!(retry_after(Some(&date)), None);
    assert_eq!(retry_after(None), None);
}
