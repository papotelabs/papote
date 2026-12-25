//! The rate limiter of the remote backend, attacked: a forged `X-Forwarded-For` from a peer that
//! is not a trusted proxy, huge and odd forwarded lists, IPv6 and IPv4-mapped addresses, the
//! global cap with a live session still connecting, and the block's growth and cap.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::remote_harness::{KEY, Opts, Rig};
use papote_server::rate_limit::{
    Door, FIRST_BLOCK, GLOBAL_BLOCK, GLOBAL_FAILURES, IP_FAILURES, MAX_BLOCK, RateLimiter, WINDOW,
    client_ip, key_of,
};
use papote_server::sessions::NowFn;
use serde_json::json;
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn limiter() -> (RateLimiter, Arc<AtomicU64>) {
    let base = Instant::now();
    let ms = Arc::new(AtomicU64::new(0));
    let read = ms.clone();
    let now: NowFn = Arc::new(move || base + Duration::from_millis(read.load(Ordering::SeqCst)));
    (RateLimiter::new(now), ms)
}

fn advance(ms: &AtomicU64, by: Duration) {
    ms.fetch_add(by.as_millis() as u64, Ordering::SeqCst);
}

/// A sign-in with a wrong key, the forwarded line given as sent.
async fn wrong_key(rig: &Rig, forwarded: &str) -> u16 {
    let body = json!({ "key": "1".repeat(64) }).to_string();
    let req = format!(
        "POST /papote/session HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\n{forwarded}\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        rig.host,
        rig.origin(),
        body.len()
    );
    rig.exchange(req.as_bytes()).await.status
}

#[tokio::test]
async fn a_forged_forwarded_for_from_an_untrusted_peer_is_ignored() {
    let rig = Rig::start(Opts::untrusted()).await;
    for i in 0..IP_FAILURES {
        let forged = format!("X-Forwarded-For: 203.0.113.{i}\r\n");
        assert_eq!(wrong_key(&rig, &forged).await, 401);
    }
    // The peer is counted, whatever it claims to be: one more claim is refused, and a header
    // that names a never-seen address, a list, IPv6, or nothing at all changes nothing.
    for forged in [
        "X-Forwarded-For: 198.51.100.77\r\n",
        "X-Forwarded-For: 198.51.100.77, 198.51.100.78\r\n",
        "X-Forwarded-For: 2001:db8::1\r\n",
        "X-Forwarded-For: 127.0.0.1\r\n",
        "X-Forwarded-For: garbage\r\n",
        "Forwarded: for=198.51.100.77\r\n",
        "X-Real-IP: 198.51.100.77\r\n",
        "",
    ] {
        assert_eq!(wrong_key(&rig, forged).await, 429, "{forged:?}");
    }
    // The same on the WebSocket door.
    let origin = rig.origin();
    let wrong = format!("papote.v1, token.{}", "1".repeat(64));
    let protocols = format!("papote.v1, token.{}", rig.session().await);
    let extra = "X-Forwarded-For: 192.0.2.99\r\n";
    let bytes = rig.upgrade_bytes(Some(&rig.host), Some(&origin), Some(&wrong), extra);
    assert_eq!(rig.handshake(&bytes).await.0.status, 429);
    // A live session from the same blocked peer opens: a block never locks the person out.
    let bytes = rig.upgrade_bytes(Some(&rig.host), Some(&origin), Some(&protocols), extra);
    assert_eq!(rig.handshake(&bytes).await.0.status, 101);
}

#[tokio::test]
async fn behind_a_trusted_proxy_only_the_rightmost_untrusted_entry_counts() {
    let rig = Rig::start(Opts::default()).await;
    // 5 failures from one client; the left of the list is forged differently each time and is
    // 1000 entries long: it does not hide the client.
    for i in 0..IP_FAILURES {
        let forged: Vec<String> = (0..1000)
            .map(|n| format!("10.{}.{}.{}", i, n / 250, n % 250))
            .collect();
        let line = format!("X-Forwarded-For: {}, 198.51.100.5\r\n", forged.join(", "));
        assert_eq!(wrong_key(&rig, &line).await, 401);
    }
    assert_eq!(
        wrong_key(&rig, "X-Forwarded-For: forged, 198.51.100.5\r\n").await,
        429
    );
    // The proxy's own address at the right end is skipped, and so is a second proxy line.
    assert_eq!(
        wrong_key(&rig, "X-Forwarded-For: 198.51.100.5, 127.0.0.1\r\n").await,
        429
    );
    assert_eq!(
        wrong_key(
            &rig,
            "X-Forwarded-For: forged\r\nX-Forwarded-For: 198.51.100.5\r\n"
        )
        .await,
        429,
        "two header lines are one list"
    );
    // Another client behind the same proxy is not blocked.
    assert_eq!(
        wrong_key(&rig, "X-Forwarded-For: 198.51.100.6\r\n").await,
        401
    );
    // An entry that is not an address makes every client behind the proxy one (the proxy's own
    // count): that errs on the side of blocking, never of letting a forger pick its own count.
    let junk = "X-Forwarded-For: not-an-address\r\n";
    for _ in 0..IP_FAILURES {
        assert_eq!(wrong_key(&rig, junk).await, 401);
    }
    assert_eq!(
        wrong_key(&rig, "X-Forwarded-For: 198.51.100.201\r\n").await,
        401
    );
    assert_eq!(wrong_key(&rig, junk).await, 429);
    assert_eq!(
        wrong_key(&rig, "").await,
        429,
        "no header: the proxy itself"
    );
}

#[tokio::test]
async fn ipv6_clients_count_by_prefix_and_mapped_ipv4_as_ipv4() {
    let rig = Rig::start(Opts::default()).await;
    // Three failures from one address of a /64, two from another of the same /64.
    for a in [
        "2001:db8:1:2::1",
        "2001:db8:1:2::1",
        "2001:db8:1:2::1",
        "2001:db8:1:2:ffff::9",
    ] {
        assert_eq!(
            wrong_key(&rig, &format!("X-Forwarded-For: {a}\r\n")).await,
            401
        );
    }
    assert_eq!(
        wrong_key(
            &rig,
            "X-Forwarded-For: 2001:db8:1:2:aaaa:bbbb:cccc:dddd\r\n"
        )
        .await,
        401,
        "the fifth failure of the prefix is still answered 401"
    );
    assert_eq!(
        wrong_key(&rig, "X-Forwarded-For: 2001:db8:1:2::77\r\n").await,
        429
    );
    // Another /64 of the same /48 is its own client.
    assert_eq!(
        wrong_key(&rig, "X-Forwarded-For: 2001:db8:1:3::1\r\n").await,
        401
    );
    // An IPv4-mapped address is the IPv4 address.
    for a in [
        "198.51.100.9",
        "::ffff:198.51.100.9",
        "::ffff:c633:6409",
        "198.51.100.9",
    ] {
        assert_eq!(
            wrong_key(&rig, &format!("X-Forwarded-For: {a}\r\n")).await,
            401
        );
    }
    assert_eq!(
        wrong_key(&rig, "X-Forwarded-For: ::ffff:198.51.100.9\r\n").await,
        401
    );
    assert_eq!(
        wrong_key(&rig, "X-Forwarded-For: 198.51.100.9\r\n").await,
        429
    );
}

#[tokio::test]
async fn once_every_address_has_failed_wrong_guesses_wait_but_the_right_credential_passes() {
    let rig = Rig::start(Opts::default()).await;
    let session = rig.session().await;
    let open = rig.session().await; // another, for the sign-out below
    // One failure from each of GLOBAL_FAILURES addresses: none is blocked on its own.
    for i in 0..GLOBAL_FAILURES {
        let line = format!("X-Forwarded-For: 192.0.2.{}\r\n", i + 1);
        assert_eq!(wrong_key(&rig, &line).await, 401, "failure {i}");
    }
    // The global cap is on: a wrong guess, from an address never seen, is told to wait, and is
    // still counted (no new block of its own: it is the address's first failure).
    let fresh = "X-Forwarded-For: 203.0.113.250\r\n";
    let body = json!({ "key": "1".repeat(64) }).to_string();
    let wrong = format!(
        "POST /papote/session HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\n{fresh}\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        rig.host,
        rig.origin(),
        body.len()
    );
    let r = rig.exchange(wrong.as_bytes()).await;
    assert_eq!(r.status, 429, "{}", r.head);
    let retry: u64 = r.header("Retry-After").unwrap().parse().unwrap();
    assert!((1..=GLOBAL_BLOCK.as_secs()).contains(&retry), "{retry}");
    let origin = rig.origin();
    let wrong_protocols = format!("papote.v1, token.{}", "1".repeat(64));
    let bytes = rig.upgrade_bytes(
        Some(&rig.host),
        Some(&origin),
        Some(&wrong_protocols),
        fresh,
    );
    assert_eq!(rig.handshake(&bytes).await.0.status, 429);
    // The right key passes at once on both doors, the cap or not (the person is never locked out
    // by other people's guesses), and a session made before the flood opens a socket too.
    let right = json!({ "key": KEY }).to_string();
    let signed = format!(
        "POST /papote/session HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\n{fresh}\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{right}",
        rig.host,
        rig.origin(),
        right.len()
    );
    let r = rig.exchange(signed.as_bytes()).await;
    assert_eq!(r.status, 200, "{}", r.head);
    // The key itself is no socket credential in a remote backend: refused, and told to wait.
    let key_protocols = format!("papote.v1, token.{KEY}");
    let bytes = rig.upgrade_bytes(Some(&rig.host), Some(&origin), Some(&key_protocols), fresh);
    assert_eq!(rig.handshake(&bytes).await.0.status, 429);
    assert_eq!(rig.ws_status(&session).await, 101);
    assert_eq!(
        rig.delete_session(Some(&format!("Bearer {open}")))
            .await
            .status,
        204
    );
}

#[test]
fn the_block_doubles_from_a_minute_to_an_hour_and_ends_to_the_millisecond() {
    let (l, ms) = limiter();
    let who = ip("198.51.100.1");
    let mut expected = FIRST_BLOCK;
    for round in 0..12 {
        let mut started = None;
        for _ in 0..IP_FAILURES {
            started = l.failure(who);
        }
        assert_eq!(started, Some(expected), "block {round}");
        assert_eq!(l.door(who), Door::Blocked(expected));
        advance(&ms, expected - Duration::from_millis(1));
        assert!(matches!(l.door(who), Door::Blocked(w) if w == Duration::from_millis(1)));
        advance(&ms, Duration::from_millis(1));
        assert_eq!(l.door(who), Door::Open, "the block ends exactly on time");
        expected = (expected * 2).min(MAX_BLOCK);
    }
    assert_eq!(expected, MAX_BLOCK);
}

#[test]
fn the_global_block_ends_after_its_minute_and_does_not_start_again_on_its_own() {
    let (l, ms) = limiter();
    for n in 0..GLOBAL_FAILURES {
        assert_eq!(l.failure(ip(&format!("203.0.113.{n}"))), None);
    }
    assert_eq!(l.door(ip("192.0.2.1")), Door::KeyRefused(GLOBAL_BLOCK));
    advance(&ms, GLOBAL_BLOCK);
    assert_eq!(l.door(ip("192.0.2.1")), Door::Open);
    // Two failures right after the block do not renew it (the count began again).
    l.failure(ip("192.0.2.2"));
    l.failure(ip("192.0.2.3"));
    assert_eq!(l.door(ip("192.0.2.4")), Door::Open);
    // A failure inside the block does not stretch it.
    for n in 0..GLOBAL_FAILURES {
        l.failure(ip(&format!("203.0.114.{n}")));
    }
    advance(&ms, GLOBAL_BLOCK / 2);
    l.failure(ip("192.0.2.5"));
    advance(&ms, GLOBAL_BLOCK / 2);
    assert_eq!(l.door(ip("192.0.2.6")), Door::Open);
    // An address blocked on its own stays blocked when the global block is over.
    let bad = ip("198.51.100.1");
    for _ in 0..IP_FAILURES {
        l.failure(bad);
    }
    assert!(matches!(l.door(bad), Door::Blocked(_)));
    advance(&ms, WINDOW / 2);
    assert!(
        matches!(l.door(bad), Door::Blocked(_)),
        "its minute is not over"
    );
}

#[test]
fn forwarded_lists_of_every_shape_give_the_peer_or_a_real_client_and_never_hang() {
    let proxy = ip("10.0.0.1");
    let trusted = [proxy, ip("10.0.0.2")];
    let list = |s: &str| client_ip(proxy, Some(s), &trusted);
    assert_eq!(list("198.51.100.1"), ip("198.51.100.1"));
    assert_eq!(list("198.51.100.1, 10.0.0.2"), ip("198.51.100.1"));
    assert_eq!(list("10.0.0.2, 198.51.100.1"), ip("198.51.100.1"));
    assert_eq!(
        list("198.51.100.1, ::ffff:10.0.0.2"),
        ip("198.51.100.1"),
        "a mapped proxy is a proxy"
    );
    for peer_only in [
        "",
        ",",
        "198.51.100.1,",
        ", 198.51.100.1,",
        "198.51.100.1:",
        "fe80::1%eth0",
        "[2001:db8::1",
        "1.2.3",
        "1.2.3.4.5",
        "0x7f.1",
        "999.1.1.1",
        "198.51.100.1 198.51.100.2",
        "unknown",
        "10.0.0.2",
        "10.0.0.2, 10.0.0.1",
    ] {
        assert_eq!(list(peer_only), proxy, "{peer_only:?}");
    }
    // A forwarded list from a peer that is not a proxy is never read.
    assert_eq!(
        client_ip(ip("203.0.113.5"), Some("198.51.100.1"), &trusted),
        ip("203.0.113.5")
    );
    assert_eq!(
        client_ip(ip("203.0.113.5"), Some("198.51.100.1"), &[] as &[IpAddr]),
        ip("203.0.113.5")
    );
    // Long lists end at the first thing that is not an address, or run through at no cost.
    let long = vec!["10.0.0.2"; 100_000].join(",");
    assert_eq!(list(&long), proxy);
    let junk = format!("{}garbage", "10.0.0.2,".repeat(100_000));
    assert_eq!(list(&junk), proxy);
    let megabyte = ",".repeat(1 << 20);
    assert_eq!(list(&megabyte), proxy);
}

#[test]
fn prefixes_and_mapped_addresses_share_one_count() {
    assert_eq!(
        key_of(ip("2001:db8:1:2::1")),
        key_of(ip("2001:db8:1:2:ffff:ffff:ffff:ffff"))
    );
    assert_ne!(key_of(ip("2001:db8:1:2::1")), key_of(ip("2001:db8:1:3::1")));
    assert_eq!(key_of(ip("::ffff:1.2.3.4")), ip("1.2.3.4"));
    assert_eq!(
        key_of(ip("::1")),
        key_of(ip("::2")),
        "loopback v6 is one /64 too"
    );
    let (l, _) = limiter();
    for n in 0..20_000u32 {
        l.failure(ip(&format!("2001:db8:{:x}:{:x}::1", n >> 8, n & 255)));
    }
    assert!(l.tracked() <= 10_000, "{}", l.tracked());
}
