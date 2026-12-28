//! Idle sockets that fill every seat before the handshake (the attack: each closed at the
//! deadline, then opened again) must not shut out a client that speaks: the oldest connection
//! without a whole request head gives its seat up. The rig has few seats, so the test fills them
//! from one address on any OS (a flood from many loopback addresses is not possible on macOS).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::remote_harness::{KEY, Opts, Rig};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;

const SEATS: usize = 8;
/// A safety timeout only: it turns a hang into a failure.
const HANG: Duration = Duration::from_secs(60);

/// Waits until the server closes `s` (end or reset).
async fn until_closed(s: &mut TcpStream) {
    let mut byte = [0u8; 1];
    let read = async { while let Ok(1..) = s.read(&mut byte).await {} };
    tokio::time::timeout(HANG, read)
        .await
        .expect("the server never closed an idle socket");
}

/// With a TLS proxy in front of a clear-text port beyond loopback, a peer that is not a trusted
/// proxy is closed at accept: nothing is read from it and nothing is answered.
#[tokio::test]
async fn a_peer_that_is_not_a_trusted_proxy_is_closed_before_anything_is_read() {
    let rig = Rig::start(Opts {
        proxy_peers_only: true,
        ..Opts::untrusted()
    })
    .await;
    let mut s = rig.tcp().await;
    let req = format!("GET / HTTP/1.1\r\nHost: {}\r\n\r\n", rig.host);
    // The write may fail if the close came first: either way no answer comes.
    let _ = tokio::io::AsyncWriteExt::write_all(&mut s, req.as_bytes()).await;
    let mut all = Vec::new();
    let read = tokio::time::timeout(HANG, s.read_to_end(&mut all))
        .await
        .expect("the server never closed a peer that is no proxy");
    assert!(read.is_err() || all.is_empty(), "the peer was answered");
    assert!(all.is_empty(), "the peer was answered");
    // The trusted proxy is served as ever.
    let trusted = Rig::start(Opts {
        proxy_peers_only: true,
        ..Opts::default()
    })
    .await;
    assert_eq!(trusted.get("/").await.status, 200);
}

/// The image's health probe connects from 127.0.0.1 every 30 s for as long as the server runs,
/// and is closed like any peer that is no proxy: that is one line in the log, not one each time.
#[tokio::test]
async fn a_probe_from_this_machine_closed_at_accept_is_said_once_not_at_each_connect() {
    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = lines.clone();
    let rig = Rig::start(Opts {
        proxy_peers_only: true,
        log_sink: Some(Arc::new(move |line| {
            sink.lock().unwrap().push(line.to_owned());
        })),
        // No period at all: the throttle lets every line through, as it does 30 s apart.
        log_gap: Some(Duration::ZERO),
        ..Opts::untrusted()
    })
    .await;
    for _ in 0..5 {
        until_closed(&mut rig.tcp().await).await;
    }
    let logged = lines.lock().unwrap().clone();
    let said: Vec<&String> = logged
        .iter()
        .filter(|l| l.contains("not a trusted proxy"))
        .collect();
    assert_eq!(said.len(), 1, "{logged:?}");
    assert!(said[0].contains("127.0.0.1") && said[0].contains("once"));
}

#[tokio::test]
async fn idle_sockets_holding_every_seat_do_not_shut_out_the_right_key() {
    let rig = Rig::start(Opts {
        seats: Some(SEATS),
        per_ip_seats: Some(64),
        ..Opts::default()
    })
    .await;
    let mut idle = Vec::new();
    for _ in 0..SEATS {
        idle.push(rig.tcp().await);
    }
    for round in 0..SEATS * 3 {
        // Every seat is held by a socket that has said nothing: the person still signs in.
        let r = rig.sign_in(KEY).await;
        assert_eq!(r.status, 200, "round {round}: {}", r.head);
        // The attacker opens more, as the server closes its idle ones, and so keeps the seats
        // full (the sockets it was closed on are kept: dropping them would free nothing new).
        idle.push(rig.tcp().await);
        idle.push(rig.tcp().await);
    }
    // And a handshake with the right key opens a WebSocket in the same state.
    assert_eq!(rig.ws_status_signed_in().await, 101);
    // The sockets given up were the oldest ones.
    until_closed(&mut idle[0]).await;
}
