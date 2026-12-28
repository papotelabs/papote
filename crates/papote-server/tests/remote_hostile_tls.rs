//! The TLS port, hit with what is not TLS or not a well-behaved client: plain HTTP, a handshake
//! never finished (its seat comes back at the server's deadline), a hello that offers
//! only old versions, an HTTP/2-only client; and the certificate and key files, wrong in every
//! way an operator can get them.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::remote_cert;
use crate::remote_harness::{Opts, Rig};
use papote_server::network::TlsFiles;
use papote_server::tls::acceptor;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// What the server sends back, read to its end (at most 8 s).
async fn read_all(s: &mut TcpStream) -> Vec<u8> {
    let mut all = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(8), s.read_to_end(&mut all)).await;
    all
}

#[tokio::test]
async fn plain_http_and_garbage_on_the_tls_port_get_no_page() {
    let rig = Rig::start(Opts::tls()).await;
    for bytes in [
        b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n".to_vec(),
        b"GET /papote/session HTTP/1.1\r\nHost: x\r\n\r\n".to_vec(),
        b"\x00\x00\x00\x00".to_vec(),
        b"\x16\x03\x01\x00\x00".to_vec(),
        b"\x16\x03\x03\xff\xff".to_vec(),
        vec![0xff; 70_000],
        b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n".to_vec(),
    ] {
        let mut s = rig.tcp().await;
        let _ = s.write_all(&bytes).await;
        let got = read_all(&mut s).await;
        assert!(
            !got.starts_with(b"HTTP/"),
            "a page was served in clear on the TLS port"
        );
        assert!(!String::from_utf8_lossy(&got).contains("shell"));
    }
    // The port still serves TLS clients.
    assert_eq!(rig.get("/").await.status, 200);
}

#[tokio::test]
async fn a_hello_that_offers_only_old_versions_is_closed_without_a_server_hello() {
    let rig = Rig::start(Opts::tls()).await;
    // A TLS 1.0 ClientHello: version 0x0301 everywhere, one old cipher suite, no extensions.
    let mut hello = Vec::new();
    hello.extend([0x03, 0x01]); // client version
    hello.extend([0x42; 32]); // random
    hello.push(0); // session id
    hello.extend([0x00, 0x02, 0x00, 0x2f]); // TLS_RSA_WITH_AES_128_CBC_SHA
    hello.extend([0x01, 0x00]); // null compression
    let mut handshake = vec![0x01, 0x00];
    handshake.extend((hello.len() as u16).to_be_bytes());
    handshake.extend(&hello);
    let mut record = vec![0x16, 0x03, 0x01];
    record.extend((handshake.len() as u16).to_be_bytes());
    record.extend(&handshake);
    let mut s = rig.tcp().await;
    let _ = s.write_all(&record).await;
    let got = read_all(&mut s).await;
    // Nothing, or an alert (record type 21): never a ServerHello (record type 22).
    assert!(
        got.first().is_none_or(|t| *t == 0x15),
        "the server answered an old hello"
    );
    assert_eq!(rig.get("/").await.status, 200);
    // A TLS 1.2 client is served, and so is the newest.
    let mut s = rig.connect_with(&[&b"http/1.1"[..]], true).await.unwrap();
    let req = format!("GET / HTTP/1.1\r\nHost: {}\r\n\r\n", rig.host);
    s.write_all(req.as_bytes()).await.unwrap();
    let mut all = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(5), s.read_to_end(&mut all)).await;
    assert!(String::from_utf8_lossy(&all).starts_with("HTTP/1.1 200"));
}

#[tokio::test]
async fn a_client_that_speaks_only_http2_is_not_served_and_one_that_offers_both_gets_http1() {
    let rig = Rig::start(Opts::tls()).await;
    assert!(
        rig.connect_with(&[&b"h2"[..]], false).await.is_err(),
        "the server agreed to a protocol it does not speak"
    );
    // With both offered the server picks http/1.1; an HTTP/2 preface on it is a 400.
    let tcp = TcpStream::connect(("127.0.0.1", rig.port)).await.unwrap();
    let config = {
        let mut c = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(
            crate::remote_harness::provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(std::sync::Arc::new(crate::remote_harness::Pinned(
            rig.cert.clone().unwrap(),
        )))
        .with_no_client_auth();
        c.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        c
    };
    let name = rustls::pki_types::ServerName::try_from("127.0.0.1").unwrap();
    let mut tls = tokio_rustls::TlsConnector::from(std::sync::Arc::new(config))
        .connect(name, tcp)
        .await
        .unwrap();
    assert_eq!(tls.get_ref().1.alpn_protocol(), Some(&b"http/1.1"[..]));
    tls.write_all(b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n")
        .await
        .unwrap();
    let mut all = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(5), tls.read_to_end(&mut all)).await;
    assert!(String::from_utf8_lossy(&all).starts_with("HTTP/1.1 400"));
}

/// The connection's one deadline, short for these tests (the server's own is 15 s). They wait
/// for the server to close; a safety timeout only turns a hang into a failure.
const SHORT: Duration = Duration::from_millis(400);
const HANG: Duration = Duration::from_secs(60);

fn short_tls() -> Opts {
    Opts {
        deadline: Some(SHORT),
        // Every connection here is from 127.0.0.1: only the overall cap of 64 is under test.
        per_ip_seats: Some(64),
        ..Opts::tls()
    }
}

/// 64 sockets that never say a word fill the seats; the server drops the 65th at once, closes
/// the silent ones at its deadline, and then serves again.
#[tokio::test]
async fn an_unfinished_tls_handshake_gives_its_seat_back_at_the_deadline() {
    let rig = Rig::start(short_tls()).await;
    let mut idle = Vec::new();
    for _ in 0..64 {
        idle.push(rig.tcp().await);
    }
    let mut over = rig.tcp().await;
    let mut byte = [0u8; 1];
    let dropped = tokio::time::timeout(HANG, over.read(&mut byte)).await;
    assert!(
        matches!(dropped, Ok(Ok(0) | Err(_))),
        "the 65th was held, not dropped"
    );
    // The silent ones are closed by the server, not left for ever.
    for (i, s) in idle.iter_mut().enumerate() {
        let closed = tokio::time::timeout(HANG, s.read(&mut byte)).await;
        assert!(
            matches!(closed, Ok(Ok(0) | Err(_))),
            "silent socket {i} was still open"
        );
    }
    // The seats are back (the last one goes back just after its socket closes).
    let served = async {
        while rig.get("/").await.status != 200 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(HANG, served)
        .await
        .expect("the seats never came back");
}

#[tokio::test]
async fn a_client_hello_sent_in_dribbles_that_never_ends_is_cut_at_the_deadline() {
    let rig = Rig::start(short_tls()).await;
    let (mut reader, mut writer) = tokio::io::split(rig.tcp().await);
    let dribble = tokio::spawn(async move {
        // The first bytes of a hello announcing 4 KiB, then one byte every few ms.
        if writer
            .write_all(&[0x16, 0x03, 0x01, 0x10, 0x00, 0x01])
            .await
            .is_err()
        {
            return;
        }
        while writer.write_all(&[0x00]).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    });
    let mut buf = [0u8; 64];
    // If the deadline moved with each byte this would never return.
    let closed = tokio::time::timeout(HANG, async {
        while matches!(reader.read(&mut buf).await, Ok(n) if n > 0) {}
    })
    .await;
    dribble.abort();
    assert!(
        closed.is_ok(),
        "the server waited for ever on a hello that never ends"
    );
}

fn files(dir: &std::path::Path, cert: &str, key: &str) -> TlsFiles {
    TlsFiles {
        cert: dir.join(cert),
        key: dir.join(key),
    }
}

#[test]
fn certificate_and_key_files_wrong_in_every_way_are_refused_and_say_which() {
    let good = remote_cert::make();
    let other = remote_cert::make();
    let dir = tempfile::tempdir().unwrap();
    let put = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    let cert_pem = std::fs::read_to_string(&good.files.cert).unwrap();
    let key_pem = std::fs::read_to_string(&good.files.key).unwrap();
    let other_key_pem = std::fs::read_to_string(&other.files.key).unwrap();
    put("cert.pem", &cert_pem);
    put("key.pem", &key_pem);
    put("other-key.pem", &other_key_pem);
    put("empty.pem", "");
    put("text.pem", "not a pem file\n");
    put("truncated-cert.pem", &cert_pem[..cert_pem.len() / 2]);
    put("truncated-key.pem", &key_pem[..key_pem.len() / 2]);
    put(
        "encrypted-key.pem",
        &key_pem.replace("PRIVATE KEY", "ENCRYPTED PRIVATE KEY"),
    );
    put("garbled-cert.pem", &cert_pem.replace("MI", "MJ"));
    std::fs::create_dir(dir.path().join("a-folder")).unwrap();

    assert!(acceptor(&files(dir.path(), "cert.pem", "key.pem")).is_ok());
    let body_of_key = key_pem.lines().nth(1).unwrap().to_owned();
    let cases = [
        ("missing.pem", "key.pem", "--tls-cert"),
        ("cert.pem", "missing.pem", "--tls-key"),
        ("empty.pem", "key.pem", "--tls-cert"),
        ("text.pem", "key.pem", "--tls-cert"),
        ("truncated-cert.pem", "key.pem", "--tls-cert"),
        ("garbled-cert.pem", "key.pem", "--tls-cert"),
        ("a-folder", "key.pem", "--tls-cert"),
        ("cert.pem", "a-folder", "--tls-key"),
        ("cert.pem", "empty.pem", "--tls-key"),
        ("cert.pem", "text.pem", "--tls-key"),
        ("cert.pem", "truncated-key.pem", "--tls-key"),
        ("cert.pem", "encrypted-key.pem", "--tls-key"),
        ("key.pem", "cert.pem", "--tls-"),
        ("cert.pem", "cert.pem", "--tls-key"),
        ("key.pem", "key.pem", "--tls-cert"),
        ("cert.pem", "other-key.pem", "do not fit together"),
    ];
    // The indexes of the cases that went wrong, so no message formats a file name, a flag or an
    // error (which a scanner would take for a key in a log).
    let (mut accepted, mut unsaid, mut leaked) = (Vec::new(), Vec::new(), Vec::new());
    for (i, (cert, key, flag)) in cases.iter().enumerate() {
        let Err(e) = acceptor(&files(dir.path(), cert, key)) else {
            accepted.push(i);
            continue;
        };
        if !e.contains(flag) {
            unsaid.push(i);
        }
        if e.contains(&body_of_key) || e.contains(&other_key_pem[30..60]) {
            leaked.push(i);
        }
    }
    assert!(accepted.is_empty(), "cases accepted: {accepted:?}");
    assert!(
        unsaid.is_empty(),
        "cases whose error names no flag: {unsaid:?}"
    );
    assert!(
        leaked.is_empty(),
        "cases whose error holds key text: {leaked:?}"
    );
}
