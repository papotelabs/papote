//! The long static answers (over 32 KiB: the shell's bundle) hold no seat while they are written,
//! so a pool of their own bounds them: so many at once in all and for one client address, one
//! more answered 503, and a peer that takes nothing given up on long before the write's whole
//! limit. The file here is far longer than any socket buffer, so a client that stops reading
//! does hold the server's write. The tests wait on the server (an answer, a close), never on a
//! time; the exact times are in `idle_write_tests` and `front_limits`, on a paused clock.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::remote_harness::{Opts, Reply, Rig};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Longer than what the sockets of a loopback connection buffer on any system.
const LEN: u64 = 60 * 1024 * 1024;
/// A safety timeout only: it turns a hang into a failure.
const HANG: Duration = Duration::from_secs(60);

fn with_big_file(rig: &Rig) {
    let file = std::fs::File::create(rig.shell_path().join("big.bin")).unwrap();
    file.set_len(LEN).unwrap();
}

/// Asks for the big file as the client `from` (an `X-Forwarded-For` address, read when the rig
/// trusts 127.0.0.1) and reads the answer's head only: its status, and the socket, which then
/// reads nothing more unless the test does.
async fn begin(rig: &Rig, from: &str) -> (u16, TcpStream) {
    let mut s = rig.tcp().await;
    let req = format!(
        "GET /big.bin HTTP/1.1\r\nHost: {}\r\nX-Forwarded-For: {from}\r\n\r\n",
        rig.host
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut head = Vec::new();
    let read = async {
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") && s.read(&mut byte).await.unwrap_or(0) == 1 {
            head.push(byte[0]);
        }
    };
    tokio::time::timeout(HANG, read).await.expect("no answer");
    (Reply::parse(&head).status, s)
}

/// Asks again until the big file is served to `from`: one of its downloads came back.
async fn until_served(rig: &Rig, from: &str) -> TcpStream {
    let served = async {
        loop {
            let (status, s) = begin(rig, from).await;
            if status == 200 {
                break s;
            }
            assert_eq!(status, 503, "neither served nor refused as busy");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(HANG, served)
        .await
        .expect("no download came back")
}

#[tokio::test]
async fn an_address_has_so_many_long_answers_at_once_and_short_ones_are_not_counted() {
    let rig = Rig::start(Opts {
        per_ip_downloads: Some(2),
        ..Opts::untrusted()
    })
    .await;
    with_big_file(&rig);
    // Two downloads that began and then read nothing: both of the address's are taken.
    let mut held = Vec::new();
    for _ in 0..2 {
        let (status, s) = begin(&rig, "-").await;
        assert_eq!(status, 200);
        held.push(s);
    }
    let (status, _) = begin(&rig, "-").await;
    assert_eq!(status, 503, "a third long answer at once");
    // What is short is served all the same, and so is a HEAD, which sends no body.
    assert_eq!(rig.get("/").await.status, 200);
    assert_eq!(rig.get("/assets/app.js").await.status, 200);
    let head = rig.request("HEAD", "/big.bin", "").await;
    assert_eq!(head.status, 200, "{}", head.head);
    assert_eq!(head.header("content-length"), Some(LEN.to_string()));
    // One hangs up: its place is free again.
    drop(held.pop());
    held.push(until_served(&rig, "-").await);
    let (status, _) = begin(&rig, "-").await;
    assert_eq!(status, 503);
}

#[tokio::test]
async fn long_answers_are_bounded_in_all_whatever_the_addresses() {
    let rig = Rig::start(Opts {
        downloads: Some(3),
        per_ip_downloads: Some(2),
        ..Opts::default()
    })
    .await;
    with_big_file(&rig);
    // Behind the trusted proxy each client is counted under its own address.
    let (a1, _s1) = begin(&rig, "203.0.113.1").await;
    let (a2, _s2) = begin(&rig, "203.0.113.1").await;
    assert_eq!((a1, a2), (200, 200));
    let (third, _) = begin(&rig, "203.0.113.1").await;
    assert_eq!(third, 503, "over the address's own");
    let (b1, _s3) = begin(&rig, "203.0.113.2").await;
    assert_eq!(b1, 200, "another address is not held back by the first");
    // Three in all are on their way: a fourth is refused, from an address that has none.
    let (other, _) = begin(&rig, "203.0.113.3").await;
    assert_eq!(other, 503, "over the whole pool");
    assert_eq!(rig.get("/").await.status, 200);
}

#[tokio::test]
async fn a_peer_that_takes_nothing_loses_its_download_long_before_the_whole_limit() {
    // The whole limit of this file is five minutes; the stall is short here.
    let rig = Rig::start(Opts {
        per_ip_downloads: Some(1),
        stall: Some(Duration::from_millis(300)),
        ..Opts::untrusted()
    })
    .await;
    with_big_file(&rig);
    let (status, mut stalled) = begin(&rig, "-").await;
    assert_eq!(status, 200);
    // It stays connected and reads nothing. The address's one download comes back all the
    // same: the server gave up on it (the safety timeout is far under the whole limit).
    let next = until_served(&rig, "-").await;
    // What it then reads is what was already on its way, and the end: never the whole file.
    let mut got = 0u64;
    let mut buf = vec![0u8; 256 * 1024];
    let reading = async {
        while let Ok(n @ 1..) = stalled.read(&mut buf).await {
            got += n as u64;
        }
    };
    tokio::time::timeout(HANG, reading)
        .await
        .expect("the stalled download was never closed");
    assert!(got < LEN, "the whole file reached a peer given up on");
    drop(next);
}
