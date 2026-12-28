use super::*;
use crate::sessions::test_clock::TestClock;

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn limiter() -> (RateLimiter, TestClock) {
    let clock = TestClock::new();
    (RateLimiter::new(clock.now_fn()), clock)
}

fn fail_times(l: &RateLimiter, who: IpAddr, n: u32) -> Option<Duration> {
    (0..n).fold(None, |_, _| l.failure(who))
}

#[test]
fn five_failures_in_a_minute_block_one_address_only() {
    let (l, _) = limiter();
    let (a, b) = (ip("203.0.113.7"), ip("203.0.113.8"));
    assert_eq!(fail_times(&l, a, 4), None);
    assert_eq!(l.door(a), Door::Open);
    assert_eq!(l.failure(a), Some(FIRST_BLOCK));
    assert!(
        matches!(l.door(a), Door::Blocked(w) if w <= FIRST_BLOCK && w > Duration::from_secs(50))
    );
    assert_eq!(l.door(b), Door::Open, "another address is not blocked");
}

#[test]
fn failures_older_than_the_window_do_not_add_up() {
    let (l, clock) = limiter();
    let a = ip("203.0.113.7");
    assert_eq!(fail_times(&l, a, 4), None);
    clock.advance(WINDOW);
    assert_eq!(fail_times(&l, a, 4), None);
    assert_eq!(l.door(a), Door::Open);
}

#[test]
fn the_block_doubles_each_time_and_stops_at_an_hour() {
    let (l, clock) = limiter();
    let a = ip("203.0.113.7");
    let mut expected = FIRST_BLOCK;
    for _ in 0..10 {
        let wait = fail_times(&l, a, IP_FAILURES).expect("a block starts");
        assert_eq!(wait, expected.min(MAX_BLOCK));
        clock.advance(wait);
        assert_eq!(l.door(a), Door::Open, "the block ends");
        expected *= 2;
    }
    assert_eq!(fail_times(&l, a, IP_FAILURES), Some(MAX_BLOCK));
}

#[test]
fn a_quiet_hour_takes_one_step_off_the_level() {
    let (l, clock) = limiter();
    let a = ip("203.0.113.7");
    assert_eq!(fail_times(&l, a, IP_FAILURES), Some(FIRST_BLOCK));
    clock.advance(FIRST_BLOCK);
    assert_eq!(fail_times(&l, a, IP_FAILURES), Some(FIRST_BLOCK * 2));
    // A quiet time just short of the hour keeps the level: the next block is the third step.
    clock.advance(QUIET_DECAY - Duration::from_secs(1));
    assert_eq!(fail_times(&l, a, IP_FAILURES), Some(FIRST_BLOCK * 4));
    // A full quiet hour takes one step off: the next block is the third step again, not the fourth.
    clock.advance(QUIET_DECAY);
    assert_eq!(fail_times(&l, a, IP_FAILURES), Some(FIRST_BLOCK * 4));
}

#[test]
fn a_success_forgets_the_failures_but_not_a_running_block() {
    let (l, _) = limiter();
    let a = ip("203.0.113.7");
    assert_eq!(fail_times(&l, a, 4), None);
    l.success(a);
    assert_eq!(fail_times(&l, a, 4), None, "the count started again");
    assert!(l.failure(a).is_some());
    l.success(a);
    assert!(matches!(l.door(a), Door::Blocked(_)));
}

#[test]
fn many_failures_from_many_addresses_refuse_the_key_for_everyone_for_a_minute() {
    let (l, clock) = limiter();
    for i in 0..GLOBAL_FAILURES {
        // One failure each: no address is blocked on its own.
        let who = ip(&format!("10.1.{}.{}", i / 250, i % 250));
        assert_eq!(l.failure(who), None);
    }
    let stranger = ip("192.0.2.1");
    assert!(matches!(l.door(stranger), Door::KeyRefused(w) if w <= GLOBAL_BLOCK));
    clock.advance(GLOBAL_BLOCK);
    assert_eq!(l.door(stranger), Door::Open);
}

#[test]
fn memory_is_bounded() {
    let (l, _) = limiter();
    for i in 0..(MAX_TRACKED as u32 + 50) {
        let v6 = Ipv6Addr::new(0x2001, 0xdb8, (i >> 16) as u16, i as u16, 0, 0, 0, 1);
        l.failure(IpAddr::V6(v6));
    }
    assert!(l.tracked() <= MAX_TRACKED);
}

#[test]
fn ipv6_counts_by_its_prefix_and_mapped_ipv4_as_ipv4() {
    assert_eq!(
        key_of(ip("2001:db8:1:2:aaaa:bbbb:cccc:dddd")),
        ip("2001:db8:1:2::")
    );
    assert_eq!(key_of(ip("::ffff:203.0.113.7")), ip("203.0.113.7"));
    let (l, _) = limiter();
    let n = |last: u16| IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 1, 2, 0, 0, 0, last));
    for last in 0..4 {
        l.failure(n(last));
    }
    assert!(
        l.failure(n(99)).is_some(),
        "the fifth, from another address of the same /64"
    );
}

#[test]
fn forwarded_for_is_read_only_from_a_trusted_peer() {
    let trusted = [ip("10.0.0.1")];
    let xff = Some("198.51.100.9");
    assert_eq!(
        client_ip(ip("203.0.113.5"), xff, &trusted),
        ip("203.0.113.5"),
        "untrusted peer: header ignored"
    );
    assert_eq!(client_ip(ip("10.0.0.1"), xff, &trusted), ip("198.51.100.9"));
    assert_eq!(client_ip(ip("10.0.0.1"), None, &trusted), ip("10.0.0.1"));
    assert_eq!(
        client_ip(ip("10.0.0.1"), xff, &[] as &[IpAddr]),
        ip("10.0.0.1")
    );
}

#[test]
fn a_trusted_proxy_is_its_exact_address_never_its_prefix() {
    // The proxy is one IPv6 address; a neighbour in its /64 is a client, whatever it forwards.
    let proxy = ip("2001:db8:1:2::1");
    let neighbour = ip("2001:db8:1:2::bad");
    let trusted = [proxy];
    assert!(is_trusted(proxy, &trusted));
    assert!(
        !is_trusted(neighbour, &trusted),
        "a /64 neighbour is no proxy"
    );
    assert_eq!(
        client_ip(neighbour, Some("198.51.100.9"), &trusted),
        neighbour,
        "its forwarded header is never read"
    );
    assert_eq!(
        client_ip(proxy, Some("198.51.100.9"), &trusted),
        ip("198.51.100.9")
    );
    // A neighbour at the right end of the list is a client, not a proxy to skip.
    assert_eq!(
        client_ip(proxy, Some("198.51.100.9, 2001:db8:1:2::bad"), &trusted),
        neighbour
    );
    // An IPv4-mapped address is still the IPv4 address.
    assert!(is_trusted(ip("::ffff:10.0.0.1"), &[ip("10.0.0.1")]));
    assert!(is_trusted(ip("10.0.0.1"), &[ip("::ffff:10.0.0.1")]));
    assert!(!is_trusted(ip("10.0.0.2"), &[ip("10.0.0.1")]));
}

#[test]
fn a_failure_of_the_address_alone_never_starts_the_global_block() {
    let (l, _) = limiter();
    for i in 0..GLOBAL_FAILURES * 2 {
        // One address-only failure each, from many addresses.
        let who = ip(&format!("10.2.{}.{}", i / 250, i % 250));
        assert_eq!(l.failure_of_ip(who), None);
    }
    assert_eq!(l.door(ip("192.0.2.1")), Door::Open);
    // It still counts for the address.
    let a = ip("203.0.113.7");
    assert_eq!(
        (0..IP_FAILURES).fold(None, |_, _| l.failure_of_ip(a)),
        Some(FIRST_BLOCK)
    );
    assert!(matches!(l.door(a), Door::Blocked(_)));
}

#[test]
fn the_door_only_says_how_long_a_wrong_credential_waits() {
    assert_eq!(Door::Open.wait(), None);
    let w = Duration::from_secs(7);
    assert_eq!(Door::Blocked(w).wait(), Some(w));
    assert_eq!(Door::KeyRefused(w).wait(), Some(w));
}

#[test]
fn a_forwarded_entry_with_a_port_or_brackets_is_still_the_client() {
    let trusted = [ip("10.0.0.1")];
    let peer = ip("10.0.0.1");
    for (entry, client) in [
        ("1.2.3.4:5678", "1.2.3.4"),
        ("1.2.3.4", "1.2.3.4"),
        ("[2001:db8::1]", "2001:db8::1"),
        ("[2001:db8::1]:443", "2001:db8::1"),
        ("2001:db8::1", "2001:db8::1"),
        (" 198.51.100.7:80 ", "198.51.100.7"),
    ] {
        assert_eq!(
            client_ip(peer, Some(entry), &trusted),
            ip(client),
            "{entry}"
        );
    }
    // Behind another proxy that writes ports: the rightmost non-proxy is the client.
    assert_eq!(
        client_ip(peer, Some("1.2.3.4:1, 10.0.0.1:2"), &trusted),
        ip("1.2.3.4")
    );
    // Not an address: the proxy itself, as for any garbage.
    for entry in [
        "unknown",
        "1.2.3.4:",
        "1.2.3.4:port",
        "1.2.3.4:123456",
        "1.2.3.4:5:6",
        "[2001:db8::1",
        "[2001:db8::1]x",
        "[2001:db8::1]:",
        "[2001:db8::1]:44x",
        "[1.2.3.4]",
        "[]",
        ":80",
        "_hidden",
    ] {
        assert_eq!(client_ip(peer, Some(entry), &trusted), peer, "{entry}");
    }
}

#[test]
fn the_rightmost_untrusted_address_is_the_client() {
    let trusted = [ip("10.0.0.1"), ip("10.0.0.2")];
    let peer = ip("10.0.0.1");
    // A client that forges the left of the list does not choose its own address.
    let forged = Some("1.2.3.4, 198.51.100.9, 10.0.0.2");
    assert_eq!(client_ip(peer, forged, &trusted), ip("198.51.100.9"));
    assert_eq!(
        client_ip(peer, Some("198.51.100.9 , 10.0.0.2,10.0.0.1"), &trusted),
        ip("198.51.100.9")
    );
    assert_eq!(
        client_ip(peer, Some("10.0.0.2"), &trusted),
        peer,
        "all trusted: the peer"
    );
    assert_eq!(client_ip(peer, Some("1.2.3.4, not-an-ip"), &trusted), peer);
    assert_eq!(
        client_ip(peer, Some("1.2.3.4,"), &trusted),
        peer,
        "an empty entry is not an address"
    );
    assert_eq!(
        client_ip(peer, Some("2001:db8::5"), &trusted),
        ip("2001:db8::5")
    );
    assert_eq!(
        client_ip(ip("::ffff:10.0.0.1"), Some("198.51.100.9"), &trusted),
        ip("198.51.100.9")
    );
}

#[test]
fn failures_of_an_address_already_blocked_stay_out_of_the_global_total() {
    let (l, _) = limiter();
    let (a, b) = (ip("203.0.113.7"), ip("203.0.113.8"));
    assert!(fail_times(&l, a, IP_FAILURES).is_some());
    assert!(matches!(l.door(a), Door::Blocked(_)));
    // One address alone, blocked, hammers on: nobody else is slowed.
    fail_times(&l, a, GLOBAL_FAILURES * 3);
    assert_eq!(l.door(b), Door::Open);
    // The failures that came before the block did count: with the rest, the total is reached.
    for i in 0..GLOBAL_FAILURES - IP_FAILURES {
        l.failure(IpAddr::V4(Ipv4Addr::from(0x0a00_0000 + i)));
    }
    assert!(matches!(l.door(b), Door::KeyRefused(_)));
}

fn fill(l: &RateLimiter) {
    for i in 0..MAX_TRACKED as u32 {
        l.failure_of_ip(IpAddr::V4(Ipv4Addr::from(0x0a00_0000 + i)));
    }
    assert_eq!(l.tracked(), MAX_TRACKED);
}

fn newcomer(n: u32) -> IpAddr {
    IpAddr::V4(Ipv4Addr::from(0xc000_0000 + n))
}

#[test]
fn a_full_table_is_not_scanned_again_until_an_entry_can_have_expired() {
    let (l, clock) = limiter();
    fill(&l);
    l.failure_of_ip(newcomer(0));
    assert_eq!(l.scans(), 1, "the first failure of a newcomer looks");
    for n in 1..50 {
        l.failure_of_ip(newcomer(n));
        l.door(newcomer(n));
        l.success(newcomer(n));
    }
    assert_eq!(l.scans(), 1, "nothing could have expired: no new scan");
    assert_eq!(l.tracked(), MAX_TRACKED, "and a newcomer is not remembered");
    clock.advance(MAX_BLOCK - Duration::from_secs(1));
    l.failure_of_ip(newcomer(50));
    assert_eq!(l.scans(), 1, "a second short of the first expiry");
    clock.advance(Duration::from_secs(1));
    l.failure_of_ip(newcomer(51));
    assert_eq!(l.scans(), 2);
    assert_eq!(l.tracked(), 1, "the idle ones went, the newcomer is kept");
}

#[test]
fn a_scan_that_dropped_some_leaves_the_next_failure_free_to_scan() {
    let (l, clock) = limiter();
    fill(&l);
    clock.advance(MAX_BLOCK);
    l.failure_of_ip(newcomer(0));
    assert_eq!((l.scans(), l.tracked()), (1, 1));
    // Filled again with live ones, the table is looked at once more, and then left alone.
    for i in 0..MAX_TRACKED as u32 {
        l.failure_of_ip(IpAddr::V4(Ipv4Addr::from(0x0b00_0000 + i)));
    }
    assert_eq!(l.scans(), 2);
    l.failure_of_ip(newcomer(1));
    assert_eq!(l.scans(), 2);
}
