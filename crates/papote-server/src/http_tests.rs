use super::*;
use std::time::Duration;
use tokio::io::AsyncReadExt;

async fn head_of(bytes: &[u8]) -> Result<Head, HeadError> {
    let mut reader = bytes;
    read_head(&mut reader).await
}

#[tokio::test]
async fn an_answer_to_a_peer_that_reads_nothing_is_given_up_on() {
    let policy = Policy {
        csp: "default-src 'self'".into(),
        hsts: false,
    };
    let big = Response::new(200, "application/octet-stream", vec![0u8; 1 << 20]);
    // The far end of a pipe that holds 1 KiB is never read: the write cannot end.
    let (mut near, far) = tokio::io::duplex(1024);
    let within = Duration::from_millis(100);
    assert!(!write_response_within(&mut near, &big, &policy, within).await);
    drop(far);
    // A peer that reads it all gets it, and the write says so.
    let (mut near, mut far) = tokio::io::duplex(1024);
    let small = Response::text(200, "ok");
    let reader = tokio::spawn(async move {
        let mut all = Vec::new();
        far.read_to_end(&mut all).await.unwrap();
        all
    });
    assert!(write_response_within(&mut near, &small, &policy, Duration::from_secs(10)).await);
    drop(near);
    let all = reader.await.unwrap();
    assert!(all.starts_with(b"HTTP/1.1 200 OK") && all.ends_with(b"ok"));
}

#[tokio::test]
async fn debug_of_a_head_and_of_a_response_shows_no_credential() {
    // A marker that stands for a key, a bearer and a session in each place they travel.
    let marker = ["hidden", "-", "value"].concat();
    let raw = format!(
        "POST /papote/session HTTP/1.1\r\nHost: a.example\r\nAuthorization: Bearer {marker}\r\n\
         Sec-WebSocket-Protocol: papote.v1, token.{marker}\r\nContent-Length: 2\r\n\r\n{marker}"
    );
    let head = head_of(raw.as_bytes()).await.unwrap();
    let shown = format!("{head:?}");
    assert!(!shown.contains(&marker), "a head shows no value");
    assert!(shown.contains("POST") && shown.contains("/papote/session"));
    assert!(shown.contains("Authorization") && shown.contains("Sec-WebSocket-Protocol"));
    let answer = Response::json(200, &serde_json::json!({ "session": marker }));
    let shown = format!("{answer:?}");
    assert!(!shown.contains(&marker), "a response shows no body");
    assert!(shown.contains("200") && shown.contains(&answer.body_len().to_string()));
}

#[tokio::test]
async fn reads_a_head_and_keeps_what_follows() {
    let h = head_of(
        b"POST /papote/session?x=1 HTTP/1.1\r\nHost: a.example\r\nContent-Length: 2\r\n\r\n{}",
    )
    .await
    .unwrap();
    assert_eq!(
        (h.method.as_str(), h.target.as_str()),
        ("POST", "/papote/session?x=1")
    );
    assert_eq!(h.single("host"), Ok(Some("a.example")));
    assert_eq!(h.single("HOST"), Ok(Some("a.example")));
    assert_eq!(h.single("absent"), Ok(None));
    assert_eq!(h.after_head(), b"{}");
}

#[tokio::test]
async fn a_repeated_header_is_not_guessed_at() {
    let h = head_of(b"GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n")
        .await
        .unwrap();
    assert_eq!(h.single("host"), Err(Repeated));
    assert_eq!(h.all("host").collect::<Vec<_>>(), ["a", "b"]);
}

#[tokio::test]
async fn tokens_of_a_list_header_are_found_whatever_the_case() {
    let h =
        head_of(b"GET / HTTP/1.1\r\nConnection: keep-alive, UPGRADE\r\nUpgrade: WebSocket\r\n\r\n")
            .await
            .unwrap();
    assert!(h.has_token("connection", "upgrade") && h.has_token("upgrade", "websocket"));
    assert!(!h.has_token("connection", "close"));
}

#[tokio::test]
async fn refuses_what_is_not_strict_http() {
    let bad = |text: &'static [u8]| async move { head_of(text).await.unwrap_err() };
    let malformed = |e: HeadError| matches!(e, HeadError::Malformed(_));
    assert!(malformed(bad(b"GET / HTTP/1.1\r\nHost a\r\n\r\n").await));
    assert!(
        malformed(bad(b"GET / HTTP/1.1\r\n Host: a\r\n\r\n").await),
        "folded"
    );
    assert!(
        malformed(bad(b"GET / HTTP/1.1\r\nHost : a\r\n\r\n").await),
        "space before colon"
    );
    assert!(
        malformed(bad(b"GET / HTTP/1.1\r\nX: a\x01b\r\n\r\n").await),
        "control char"
    );
    assert!(
        malformed(bad(b"GET / HTTP/1.1\r\nX: a\nb\r\n\r\n").await),
        "bare LF in a value"
    );
    assert!(malformed(bad(b"GET / HTTP/2.0\r\n\r\n").await));
    assert!(malformed(bad(b"get / HTTP/1.1\r\n\r\n").await));
    assert!(malformed(bad(b"GET /a b HTTP/1.1\r\n\r\n").await));
    assert!(malformed(bad(b"GET\r\n\r\n").await));
    assert_eq!(
        bad(b"GET / HTTP/1.1\r\nHost: a\r\n").await,
        HeadError::Closed
    );
}

#[tokio::test]
async fn a_head_over_the_limit_or_with_too_many_headers_is_refused() {
    let mut big = b"GET / HTTP/1.1\r\n".to_vec();
    big.extend(std::iter::repeat_n(b'a', MAX_HEAD));
    assert_eq!(head_of(&big).await.unwrap_err(), HeadError::TooLarge);
    let mut many = String::from("GET / HTTP/1.1\r\n");
    for i in 0..=MAX_HEADERS {
        many.push_str(&format!("X-{i}: v\r\n"));
    }
    many.push_str("\r\n");
    let e = head_of(many.as_bytes()).await.unwrap_err();
    assert!(matches!(e, HeadError::Malformed(_)));
    let long = format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(MAX_TARGET));
    assert!(matches!(
        head_of(long.as_bytes()).await.unwrap_err(),
        HeadError::Malformed(_)
    ));
}

#[tokio::test]
async fn a_peer_that_stops_sending_is_given_up_on_by_the_callers_timeout() {
    let (_client, mut server) = tokio::io::duplex(64);
    let waiting =
        tokio::time::timeout(std::time::Duration::from_millis(50), read_head(&mut server));
    assert!(waiting.await.is_err());
}

#[tokio::test]
async fn answers_carry_the_security_headers_and_close() {
    let policy = Policy {
        csp: "default-src 'self'".into(),
        hsts: true,
    };
    let mut out = Vec::new();
    let resp = Response::text(404, "nope").with("Retry-After", "5");
    write_response(&mut out, &resp, &policy).await.unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with("HTTP/1.1 404 Not Found\r\n"));
    for needed in [
        "Content-Length: 4\r\n",
        "Connection: close\r\n",
        "Content-Security-Policy: default-src 'self'\r\n",
        "X-Content-Type-Options: nosniff\r\n",
        "Referrer-Policy: no-referrer\r\n",
        "X-Frame-Options: DENY\r\n",
        "Strict-Transport-Security: max-age=31536000\r\n",
        "Cache-Control: no-store\r\n",
        "Retry-After: 5\r\n",
    ] {
        assert!(text.contains(needed), "{needed}\n{text}");
    }
    assert!(text.ends_with("\r\n\r\nnope"));
    assert!(
        !text.contains("includeSubDomains"),
        "the other names of the host are not ours to pin"
    );
    assert!(!text.to_lowercase().contains("set-cookie"));
    let mut plain = Vec::new();
    let no_hsts = Policy {
        hsts: false,
        ..policy
    };
    write_response(
        &mut plain,
        &Response::text(200, "x").without_body(),
        &no_hsts,
    )
    .await
    .unwrap();
    let plain = String::from_utf8(plain).unwrap();
    assert!(
        !plain.contains("Strict-Transport-Security") && plain.contains("Content-Length: 1\r\n")
    );
    assert!(plain.ends_with("\r\n\r\n"));
}

/// A reader that gives its bytes `chunk` at a time, so the end of a head can fall anywhere
/// across the reads.
struct Dribble<'a> {
    left: &'a [u8],
    chunk: usize,
}

impl AsyncRead for Dribble<'_> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let n = self.chunk.min(self.left.len()).min(buf.remaining());
        let (now, rest) = self.left.split_at(n);
        buf.put_slice(now);
        self.left = rest;
        Poll::Ready(Ok(()))
    }
}

#[tokio::test]
async fn the_end_of_a_head_is_found_wherever_it_falls_across_the_reads() {
    let body = b"{\"key\":\"x\"}";
    let mut bytes = b"POST /papote/session HTTP/1.1\r\nHost: a.example\r\nX-A: b\r\n\r\n".to_vec();
    let head_len = bytes.len();
    bytes.extend_from_slice(body);
    for chunk in 1..=9 {
        let mut reader = Dribble {
            left: &bytes,
            chunk,
        };
        let h = read_head(&mut reader).await.unwrap();
        assert_eq!(h.head_len, head_len, "chunk {chunk}");
        assert_eq!(h.single("x-a"), Ok(Some("b")), "chunk {chunk}");
        assert!(
            h.after_head().len() < body.len() + chunk,
            "never read much past the head"
        );
        assert_eq!(&h.raw[..head_len], &bytes[..head_len]);
    }
    // A CR LF CR LF split 1+3 and 3+1, and a lone CR LF CR that never completes.
    for chunk in [1, 3] {
        let mut reader = Dribble {
            left: b"GET / HTTP/1.1\r\n\r\n",
            chunk,
        };
        assert!(read_head(&mut reader).await.is_ok(), "chunk {chunk}");
    }
    let mut reader = Dribble {
        left: b"GET / HTTP/1.1\r\nHost: a\r\n\r",
        chunk: 2,
    };
    assert_eq!(read_head(&mut reader).await.unwrap_err(), HeadError::Closed);
}

#[tokio::test]
async fn a_file_is_streamed_in_full_and_never_more_than_its_announced_length() {
    let policy = Policy {
        csp: "default-src 'self'".into(),
        hsts: false,
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.bin");
    // Several chunks long, and not a multiple of any buffer size.
    let content: Vec<u8> = (0..300_007u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&path, &content).unwrap();
    let send = |len: u64, head_only: bool| {
        let path = path.clone();
        let policy = policy.clone();
        async move {
            let file = tokio::fs::File::open(&path).await.unwrap();
            let mut response = Response::file(200, "application/octet-stream", file, len);
            if head_only {
                response = response.without_body();
            }
            assert_eq!(response.body_len(), len);
            let mut out = Vec::new();
            let result = write_response(&mut out, &response, &policy).await;
            (result, out)
        }
    };
    let (result, out) = send(content.len() as u64, false).await;
    result.unwrap();
    let split = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let head = String::from_utf8_lossy(&out[..split]).into_owned();
    assert!(head.contains(&format!("Content-Length: {}\r\n", content.len())));
    assert_eq!(&out[split..], &content[..], "the whole file, byte for byte");
    // Announced shorter than the file: exactly that many bytes follow.
    let (result, out) = send(1000, false).await;
    result.unwrap();
    let split = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    assert_eq!(&out[split..], &content[..1000]);
    // A HEAD sends the length and no byte of the file.
    let (result, out) = send(content.len() as u64, true).await;
    result.unwrap();
    assert!(out.ends_with(b"\r\n\r\n"));
    // A file that is shorter than announced (it shrank after it was measured): the answer is an
    // error, the peer sees a body cut short, never padding.
    let (result, _) = send(content.len() as u64 + 10, false).await;
    assert_eq!(
        result.unwrap_err().kind(),
        std::io::ErrorKind::UnexpectedEof
    );
}

#[tokio::test]
async fn a_file_answer_is_written_once_and_through_a_pipe_far_smaller_than_the_file() {
    let policy = Policy {
        csp: "default-src 'self'".into(),
        hsts: false,
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("f.bin");
    std::fs::write(&path, vec![7u8; 200_000]).unwrap();
    let file = tokio::fs::File::open(&path).await.unwrap();
    let response = Response::file(200, "application/octet-stream", file, 200_000);
    // A pipe holding 1 KiB: the write only advances as the far end reads, chunk by chunk.
    let (mut near, mut far) = tokio::io::duplex(1024);
    let writer = tokio::spawn(async move {
        let first = write_response(&mut near, &response, &policy).await;
        let again = write_response(&mut near, &response, &policy).await;
        (first, again)
    });
    let mut all = Vec::new();
    far.read_to_end(&mut all).await.unwrap();
    let (first, again) = writer.await.unwrap();
    first.unwrap();
    assert!(again.is_err(), "the file was already sent");
    assert_eq!(all.iter().filter(|b| **b == 7).count(), 200_000);
}

#[tokio::test]
async fn a_replayed_socket_gives_its_first_bytes_then_the_rest() {
    let (mut client, server) = tokio::io::duplex(64);
    let mut replay = Replay::new(b"abc".to_vec(), server);
    tokio::io::AsyncWriteExt::write_all(&mut client, b"def")
        .await
        .unwrap();
    let mut got = [0u8; 6];
    replay.read_exact(&mut got).await.unwrap();
    assert_eq!(&got, b"abcdef");
    tokio::io::AsyncWriteExt::write_all(&mut replay, b"back")
        .await
        .unwrap();
    let mut back = [0u8; 4];
    client.read_exact(&mut back).await.unwrap();
    assert_eq!(&back, b"back");
}
