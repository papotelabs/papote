//! Slow and idle clients of the remote backend: the one deadline before a handshake has passed
//! (head, body and the answer's write all count against it), the seats of an address, and the
//! throttled log lines an outsider can make. The rig shortens the server's deadline; the tests
//! wait for the server to close or for a seat to come back, never for a time to pass.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::remote_harness::{LogSink, Opts, Reply, Rig};
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// The one deadline before a handshake has passed, short for these tests (the server's own is
/// 15 s). A safety timeout only turns a hang into a failure.
const SHORT: Duration = Duration::from_millis(400);
const HANG: Duration = Duration::from_secs(60);

fn short() -> Opts {
    Opts {
        deadline: Some(SHORT),
        ..Opts::default()
    }
}

/// A sign-in POST head (no body), announcing `length` bytes.
fn post_head(rig: &Rig, length: usize) -> Vec<u8> {
    format!(
        "POST /papote/session HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\n\
         Content-Type: application/json\r\nContent-Length: {length}\r\n\r\n",
        rig.host,
        rig.origin()
    )
    .into_bytes()
}

/// A slow writer: the bytes of `first` then `filler` for ever, one at a time, a few ms apart,
/// until the server closes. Counts what it wrote.
fn dribble(
    mut writer: tokio::io::WriteHalf<TcpStream>,
    first: Vec<u8>,
    filler: u8,
    sent: Arc<AtomicUsize>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        for byte in first.into_iter().chain(std::iter::repeat(filler)) {
            if writer.write_all(&[byte]).await.is_err() {
                return;
            }
            sent.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
}

async fn until_closed(reader: &mut tokio::io::ReadHalf<TcpStream>) -> Vec<u8> {
    let mut all = Vec::new();
    let mut buf = [0u8; 256];
    let read = async {
        while let Ok(n @ 1..) = reader.read(&mut buf).await {
            all.extend_from_slice(&buf[..n]);
        }
    };
    tokio::time::timeout(HANG, read)
        .await
        .expect("the server never gave up on a client that dribbles");
    all
}

#[tokio::test]
async fn a_head_dribbled_byte_by_byte_is_cut_at_the_deadline_whatever_it_sends() {
    let rig = Rig::start(short()).await;
    let (mut reader, writer) = tokio::io::split(rig.tcp().await);
    let sent = Arc::new(AtomicUsize::new(0));
    // A byte every few ms: well inside any per-read timeout, never ending the head.
    let first = b"GET / HTTP/1.1\r\nX-A: ".to_vec();
    let writing = dribble(writer, first, b'a', sent.clone());
    // If the deadline moved with each byte this would never return.
    let answer = until_closed(&mut reader).await;
    writing.abort();
    assert!(
        sent.load(Ordering::SeqCst) > 0,
        "the client was cut before it sent anything"
    );
    assert!(!String::from_utf8_lossy(&answer).contains("200 OK"));
    // The seat went back with it, and the server serves on.
    assert_eq!(rig.get("/").await.status, 200);
}

#[tokio::test]
async fn the_one_deadline_covers_the_head_and_the_body_together() {
    // A body that dribbles after a head that came at once: no deadline of its own, the
    // connection's one runs out.
    let rig = Rig::start(short()).await;
    let (mut reader, writer) = tokio::io::split(rig.tcp().await);
    let sent = Arc::new(AtomicUsize::new(0));
    let writing = dribble(writer, post_head(&rig, 4096), b' ', sent.clone());
    let answer = until_closed(&mut reader).await;
    writing.abort();
    let reply = Reply::parse(&answer);
    assert!(reply.status == 408 || reply.status == 0, "{}", reply.head);
    assert!(!reply.text().contains("session"), "a half body signed in");
    assert_eq!(rig.get("/").await.status, 200);
}

#[tokio::test]
async fn a_body_that_stops_arriving_is_given_up_on() {
    let rig = Rig::start(short()).await;
    let mut partial = post_head(&rig, 100);
    partial.extend_from_slice(b"{\"key\":\"abc");
    let r = rig.exchange_within(&partial, HANG).await;
    assert!(r.status == 408 || r.status == 0, "{}", r.head);
    assert!(!r.text().contains("session"));
}

/// Waits until a request of the rig is served: a seat of its address is free (a seat goes back
/// just after the answer's end, so the first try after a close may still find none).
async fn until_served(rig: &Rig) {
    let served = async {
        while rig.get("/").await.status != 200 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(HANG, served)
        .await
        .expect("no seat came back");
}

#[tokio::test]
async fn a_client_that_says_nothing_is_dropped_at_the_deadline_and_its_seat_comes_back() {
    let opts = Opts {
        deadline: Some(SHORT),
        per_ip_seats: Some(1),
        ..Opts::untrusted()
    };
    let rig = Rig::start(opts).await;
    let (mut reader, _writer) = tokio::io::split(rig.tcp().await);
    // The only seat of 127.0.0.1 is held by the silent client until the server cuts it.
    assert!(until_closed(&mut reader).await.is_empty());
    until_served(&rig).await;
}

/// A client that asks for a big file and never reads it does not hold its seat: the seat goes back
/// before the answer is written (the write has a limit of its own, which the connection's short
/// deadline of the rig does not cut). One seat for an address, so another request being served is
/// what says the seat is back. The write's own limit for a client that takes nothing is tested in
/// http_tests (an_answer_to_a_peer_that_reads_nothing_is_given_up_on).
#[tokio::test]
async fn a_client_that_never_reads_a_big_answer_does_not_hold_its_seat() {
    let opts = Opts {
        deadline: Some(SHORT),
        per_ip_seats: Some(1),
        ..Opts::untrusted()
    };
    let rig = Rig::start(opts).await;
    let big = rig.shell_path().join("big.bin");
    let file = std::fs::File::create(&big).unwrap();
    file.set_len(60 * 1024 * 1024).unwrap();
    let mut s = rig.tcp().await;
    let req = format!("GET /big.bin HTTP/1.1\r\nHost: {}\r\n\r\n", rig.host);
    s.write_all(req.as_bytes()).await.unwrap();
    // The answer has begun when its first byte is here; `s` then reads nothing more.
    let mut first = [0u8; 1];
    tokio::time::timeout(HANG, s.read_exact(&mut first))
        .await
        .expect("no answer")
        .unwrap();
    until_served(&rig).await;
}

/// A slow link must be able to finish a big file: its download is longer than the connection's
/// deadline before a handshake, which does not apply to the write of a static answer. The reader
/// takes a chunk, then waits a little (it is slow by nature), and the test waits on its bytes: all
/// of them must come. (Where the system's buffers take the whole file at once, as Windows'
/// loopback does, no write ever blocks and this only checks the answer is whole.)
#[tokio::test]
async fn a_big_file_reaches_a_reader_slower_than_the_deadline() {
    const LEN: usize = 24 * 1024 * 1024;
    let opts = Opts {
        deadline: Some(SHORT),
        per_ip_seats: Some(1),
        ..Opts::untrusted()
    };
    let rig = Rig::start(opts).await;
    let file = std::fs::File::create(rig.shell_path().join("big.bin")).unwrap();
    file.set_len(LEN as u64).unwrap();
    let mut s = rig.tcp().await;
    let req = format!("GET /big.bin HTTP/1.1\r\nHost: {}\r\n\r\n", rig.host);
    s.write_all(req.as_bytes()).await.unwrap();
    let started = tokio::time::Instant::now();
    let mut got = Vec::new();
    let mut buf = vec![0u8; 64 * 1024];
    let reading = async {
        loop {
            match s.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => got.extend_from_slice(&buf[..n]),
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    };
    tokio::time::timeout(HANG, reading)
        .await
        .expect("the download never ended");
    let reply = Reply::parse(&got);
    assert_eq!(reply.status, 200, "{}", reply.head);
    assert_eq!(reply.body.len(), LEN, "the answer was cut");
    assert!(
        started.elapsed() > SHORT,
        "the reader was not slower than the deadline: the test proved nothing"
    );
}

/// Waits until `connection` is closed by the server (or `HANG` passes, a failure).
async fn closed_by_server(connection: &mut TcpStream) -> bool {
    let mut byte = [0u8; 1];
    let read = tokio::time::timeout(HANG, connection.read(&mut byte)).await;
    matches!(read, Ok(Ok(0) | Err(_)))
}

#[tokio::test]
async fn an_address_holds_at_most_its_share_of_unauthenticated_seats() {
    let opts = Opts {
        per_ip_seats: Some(8),
        ..Opts::untrusted()
    };
    let rig = Rig::start(opts).await;
    let mut idle = Vec::new();
    for _ in 0..8 {
        idle.push(rig.tcp().await);
    }
    // The ninth, from the same address, is closed at once; the eight keep their seats.
    let mut ninth = rig.tcp().await;
    assert!(closed_by_server(&mut ninth).await, "a ninth seat was given");
    // Hanging up one gives its seat back: a real request is served again.
    drop(idle.pop());
    until_served(&rig).await;
    drop(idle);
}

#[tokio::test]
async fn behind_a_trusted_proxy_the_seats_are_counted_per_client_once_known() {
    // The proxy (127.0.0.1) is not counted at accept: ten idle connections from it are held (the
    // overall cap is 64). A client's requests are counted under its own address.
    let opts = Opts {
        per_ip_seats: Some(2),
        ..Opts::default()
    };
    let rig = Rig::start(opts).await;
    let mut idle = Vec::new();
    for _ in 0..10 {
        idle.push(rig.tcp().await);
    }
    // All ten are open at once and each is served (a third one of an address would have been
    // dropped at accept): none was refused for the proxy's address.
    for (n, s) in idle.iter_mut().enumerate() {
        let req = format!(
            "GET / HTTP/1.1\r\nHost: {}\r\nX-Forwarded-For: 198.51.100.{n}\r\n\r\n",
            rig.host
        );
        s.write_all(req.as_bytes()).await.unwrap();
    }
    for s in &mut idle {
        let mut all = Vec::new();
        tokio::time::timeout(HANG, s.read_to_end(&mut all))
            .await
            .expect("no answer")
            .unwrap();
        assert_eq!(Reply::parse(&all).status, 200);
    }
    drop(idle);
    // A client's own address is capped once the head names it: two slow requests of one client
    // hold its two seats, a third is refused with a 503.
    let client = "X-Forwarded-For: 203.0.113.77\r\n";
    let head = format!("GET / HTTP/1.1\r\nHost: {}\r\n{client}", rig.host);
    let mut slow = Vec::new();
    for _ in 0..2 {
        let mut s = rig.tcp().await;
        // A POST whose body never comes: it sits at the server with its seat, and its client is
        // known from its head.
        let post = format!(
            "POST /papote/session HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\n{client}\
             Content-Type: application/json\r\nContent-Length: 50\r\n\r\n",
            rig.host,
            rig.origin()
        );
        s.write_all(post.as_bytes()).await.unwrap();
        slow.push(s);
    }
    let third = format!("{head}\r\n");
    // The server counts the first two when it has read their heads: retry until it refuses.
    let refused = async {
        loop {
            let r = rig.exchange(third.as_bytes()).await;
            if r.status == 503 {
                break r;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let r = tokio::time::timeout(HANG, refused)
        .await
        .expect("a third connection of one client was never refused");
    assert_eq!(r.status, 503, "{}", r.head);
    // Another client behind the same proxy is served.
    let other = format!(
        "GET / HTTP/1.1\r\nHost: {}\r\nX-Forwarded-For: 203.0.113.78\r\n\r\n",
        rig.host
    );
    assert_eq!(rig.exchange(other.as_bytes()).await.status, 200);
    drop(slow);
}

fn capture() -> (LogSink, Arc<Mutex<Vec<String>>>) {
    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = lines.clone();
    let sink: LogSink = Arc::new(move |line| sink.lock().unwrap().push(line.to_owned()));
    (sink, lines)
}

#[tokio::test]
async fn refused_requests_are_logged_once_per_reason_not_once_each() {
    let (sink, lines) = capture();
    let rig = Rig::start(Opts {
        log_sink: Some(sink),
        ..Opts::default()
    })
    .await;
    let host = "GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n";
    for _ in 0..20 {
        assert_eq!(rig.exchange(host.as_bytes()).await.status, 403);
        assert_eq!(rig.exchange(b"GARBAGE\r\n\r\n").await.status, 400);
        // A handshake with a foreign Origin: refused, not a wrong credential.
        let protocols = format!("papote.v1, token.{}", "1".repeat(64));
        let bytes = rig.upgrade_bytes(
            Some(&rig.host),
            Some("https://evil.example"),
            Some(&protocols),
            "X-Forwarded-For: 203.0.113.5\r\n",
        );
        assert_eq!(rig.handshake(&bytes).await.0.status, 403);
    }
    let logged = lines.lock().unwrap().clone();
    let count = |needle: &str| logged.iter().filter(|l| l.contains(needle)).count();
    assert_eq!(count("bad Host"), 1, "{logged:?}");
    assert_eq!(count("malformed request"), 1, "{logged:?}");
    assert_eq!(count("refused a WebSocket"), 1, "{logged:?}");
    // And what they say holds no secret: nothing sent is repeated but the peer and the reason.
    assert!(logged.iter().all(|l| !l.contains(&"1".repeat(64))));
    // Wrong keys, again and again from one address: one "refused" line, however many.
    let body = json!({ "key": "1".repeat(64) }).to_string();
    let from = |ip: &str| format!("X-Forwarded-For: {ip}\r\n");
    for _ in 0..12 {
        rig.post_session(&body, &from("203.0.113.7")).await;
    }
    let count_wrong = || {
        let logged = lines.lock().unwrap().clone();
        let wrong = logged
            .iter()
            .filter(|l| l.contains("wrong access key at sign-in"));
        wrong.count()
    };
    assert_eq!(count_wrong(), 1);
    // Another address is not hidden by it: its first refusal has its line.
    rig.post_session(&body, &from("203.0.113.8")).await;
    assert_eq!(count_wrong(), 2);
}
