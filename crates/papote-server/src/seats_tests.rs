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
fn seats_count_an_ipv6_address_by_its_56_and_the_limiter_keeps_its_64() {
    // One /56, two /64s of it: one address for seats, two for the limiter.
    let a = ip("2001:db8:1:2a00::1");
    let b = ip("2001:db8:1:2aff:1::9");
    assert_eq!(seat_key(a), seat_key(b));
    assert_ne!(key_of(a), key_of(b));
    // The next /56 is another address.
    assert_ne!(seat_key(a), seat_key(ip("2001:db8:1:2b00::1")));
    assert_eq!(seat_key(ip("::ffff:198.51.100.9")), ip("198.51.100.9"));
    let seats = Seats::new(64, 2);
    let _a = seats.take(a, false).unwrap();
    let _b = seats.take(b, false).unwrap();
    assert_eq!(
        seats.take(ip("2001:db8:1:2a80::5"), false).err(),
        Some(Full::ThisAddress)
    );
}

#[tokio::test]
async fn a_full_house_closes_the_oldest_connection_without_a_head_for_the_newcomer() {
    let seats = Seats::new(3, 8);
    let first = seats.take(ip("198.51.100.1"), false).unwrap();
    let second = seats.take(ip("198.51.100.2"), false).unwrap();
    let third = seats.take(ip("198.51.100.3"), false).unwrap();
    // The first has sent its head: it is not the one to go.
    first.head_in();
    // A held seat leaves when told: its task drops it, as `Front` does.
    let leaver = tokio::spawn(async move {
        second.evicted().await;
    });
    let newcomer = seats
        .take_or_evict(ip("198.51.100.4"), false)
        .await
        .unwrap();
    leaver.await.unwrap();
    assert_eq!(
        seats.addresses(),
        3,
        "the second one's address went, the newcomer's came"
    );
    // The oldest left is the third, still without a head.
    let leaver = tokio::spawn(async move {
        third.evicted().await;
    });
    let other = seats
        .take_or_evict(ip("198.51.100.5"), false)
        .await
        .unwrap();
    leaver.await.unwrap();
    // Every seat now holds a connection that has sent its head: the newcomer is refused.
    newcomer.head_in();
    other.head_in();
    assert_eq!(
        seats.take_or_evict(ip("198.51.100.6"), false).await.err(),
        Some(Full::Everywhere)
    );
    drop((first, newcomer, other));
}

#[tokio::test]
async fn a_connection_waiting_for_a_body_may_be_closed_again_in_the_place_its_age_gives_it() {
    let seats = Seats::new(3, 8);
    let first = seats.take(ip("198.51.100.1"), false).unwrap();
    let second = seats.take(ip("198.51.100.2"), false).unwrap();
    let third = seats.take(ip("198.51.100.3"), false).unwrap();
    // All three have sent their heads; the second and the first then wait for a body.
    for seat in [&first, &second, &third] {
        seat.head_in();
    }
    second.body_awaited();
    first.body_awaited();
    // The older of the two goes first, whichever began to wait first.
    let leaver = tokio::spawn(async move {
        first.evicted().await;
    });
    let newcomer = seats
        .take_or_evict(ip("198.51.100.4"), false)
        .await
        .unwrap();
    leaver.await.unwrap();
    newcomer.head_in();
    // The second one's body came: it is kept, and so is everyone.
    second.head_in();
    assert_eq!(
        seats.take_or_evict(ip("198.51.100.5"), false).await.err(),
        Some(Full::Everywhere)
    );
    let told = tokio::time::timeout(Duration::ZERO, second.evicted()).await;
    assert!(told.is_err(), "a whole request was told to leave");
    drop((second, third, newcomer));
    assert_eq!(seats.addresses(), 0);
}

#[tokio::test]
async fn an_address_at_its_cap_is_refused_without_closing_anyone() {
    let seats = Seats::new(2, 1);
    let held = seats.take(ip("198.51.100.1"), false).unwrap();
    let _other = seats.take(ip("198.51.100.2"), false).unwrap();
    assert_eq!(
        seats.take_or_evict(ip("198.51.100.1"), false).await.err(),
        Some(Full::ThisAddress)
    );
    // The seat was not told to leave: its signal is still pending when polled.
    let told = tokio::time::timeout(Duration::ZERO, held.evicted()).await;
    assert!(told.is_err());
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
