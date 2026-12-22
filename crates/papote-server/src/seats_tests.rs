use super::*;

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

#[test]
fn an_address_holds_at_most_its_share_and_gets_a_seat_back_when_one_drops() {
    let seats = Seats::new(64, 3);
    let held: Vec<Seat> = (0..3)
        .map(|_| seats.take(ip("198.51.100.1"), false).unwrap())
        .collect();
    assert_eq!(
        seats.take(ip("198.51.100.1"), false).err(),
        Some(Full::ThisAddress)
    );
    // Another address is not affected.
    let other = seats.take(ip("198.51.100.2"), false).unwrap();
    assert_eq!(seats.addresses(), 2);
    let mut held = held;
    drop(held.pop());
    assert!(seats.take(ip("198.51.100.1"), false).is_ok());
    drop((held, other));
    assert_eq!(seats.addresses(), 0, "every seat came back");
}

#[test]
fn the_overall_cap_still_holds_and_a_refused_address_takes_no_seat() {
    let seats = Seats::new(2, 8);
    let a = seats.take(ip("198.51.100.1"), false).unwrap();
    let b = seats.take(ip("198.51.100.2"), false).unwrap();
    assert_eq!(
        seats.take(ip("198.51.100.3"), false).err(),
        Some(Full::Everywhere)
    );
    assert_eq!(
        seats.addresses(),
        2,
        "a refusal left nothing counted for its address"
    );
    drop(a);
    assert!(seats.take(ip("198.51.100.3"), false).is_ok());
    drop(b);
}

#[test]
fn an_ipv6_prefix_and_a_mapped_ipv4_count_as_the_rate_limiter_counts() {
    let seats = Seats::new(64, 2);
    let _a = seats.take(ip("2001:db8:1:2::1"), false).unwrap();
    let _b = seats.take(ip("2001:db8:1:2:ffff::9"), false).unwrap();
    assert_eq!(
        seats.take(ip("2001:db8:1:2::77"), false).err(),
        Some(Full::ThisAddress),
        "one /64"
    );
    let _c = seats.take(ip("198.51.100.9"), false).unwrap();
    let _d = seats.take(ip("::ffff:198.51.100.9"), false).unwrap();
    assert!(seats.take(ip("198.51.100.9"), false).is_err());
}

#[test]
fn a_trusted_proxy_is_not_counted_until_its_client_is_known() {
    let seats = Seats::new(64, 2);
    // Ten connections from the proxy: none counted per address.
    let mut from_proxy: Vec<Seat> = (0..10)
        .map(|_| seats.take(ip("10.0.0.1"), true).unwrap())
        .collect();
    assert_eq!(seats.addresses(), 0);
    // Their clients are known: two of the same address fit, the third is refused and stays
    // where it was.
    assert!(from_proxy[0].move_to(ip("203.0.113.5")));
    assert!(from_proxy[1].move_to(ip("203.0.113.5")));
    assert!(!from_proxy[2].move_to(ip("203.0.113.5")));
    assert!(from_proxy[2].move_to(ip("203.0.113.6")));
    assert_eq!(seats.addresses(), 2);
    // Moving to where it already is changes nothing; moving on gives the old place up.
    assert!(from_proxy[0].move_to(ip("203.0.113.5")));
    assert!(from_proxy[0].move_to(ip("203.0.113.7")));
    assert!(from_proxy[3].move_to(ip("203.0.113.5")));
    drop(from_proxy);
    assert_eq!(seats.addresses(), 0);
}
