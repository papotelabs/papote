use super::*;
use std::collections::HashSet;

fn id(n: u32) -> PushSubscriptionId {
    PushSubscriptionId::parse(&format!("ps_{n:026}")).unwrap()
}

/// Devices whose live sessions are the returned set.
fn with_live(serials: &[u64]) -> (Devices, Arc<Mutex<HashSet<u64>>>) {
    let live = Arc::new(Mutex::new(serials.iter().copied().collect::<HashSet<_>>()));
    let d = Devices::default();
    let seen = live.clone();
    d.watch_sessions(Arc::new(move |s: SessionSerial| {
        seen.lock().unwrap().contains(&s.0)
    }));
    (d, live)
}

#[test]
fn a_front_lease_holds_back_only_its_subscription_and_lapses() {
    let d = Devices::default();
    let t0 = Instant::now();
    d.bind(1, None);
    d.bind(2, None);
    d.set_front(1, &id(1), true, t0);
    assert!(d.is_front(&id(1), t0));
    assert!(!d.is_front(&id(2), t0), "another device is not held back");
    assert!(d.is_front(&id(1), t0 + FRONT_LEASE - Duration::from_secs(1)));
    assert!(
        !d.is_front(&id(1), t0 + FRONT_LEASE),
        "a frozen phone lapses"
    );
    // Repeated, it holds again; `front: false` ends it at once.
    d.set_front(1, &id(1), true, t0 + FRONT_LEASE);
    assert!(d.is_front(&id(1), t0 + FRONT_LEASE));
    d.set_front(1, &id(1), false, t0 + FRONT_LEASE);
    assert!(!d.is_front(&id(1), t0 + FRONT_LEASE));
}

#[test]
fn a_closed_connection_ends_its_lease_not_another_ones() {
    let d = Devices::default();
    let now = Instant::now();
    d.bind(1, None);
    d.bind(2, None);
    d.set_front(1, &id(1), true, now);
    d.set_front(2, &id(1), true, now);
    d.release(1);
    assert!(d.is_front(&id(1), now), "its other tab is still in front");
    d.release(2);
    assert!(!d.is_front(&id(1), now));
}

#[test]
fn a_sign_out_takes_the_ids_of_its_session_and_refuses_new_ones() {
    let d = Devices::default();
    let (a, b) = (SessionSerial(1), SessionSerial(2));
    d.bind(1, Some(a));
    d.bind(2, Some(a));
    d.bind(3, Some(b));
    d.bind(4, None);
    assert!(d.tie_of(1).unwrap().add(&id(1)));
    assert!(d.tie_of(2).unwrap().add(&id(2)));
    assert!(d.tie_of(3).unwrap().add(&id(3)));
    assert!(d.tie_of(4).is_none(), "no session, nothing to tie");
    let in_flight = d.tie_of(1).unwrap();
    let mut gone = d.sign_out(a);
    gone.sort();
    assert_eq!(gone, [id(1), id(2)]);
    assert!(in_flight.ended());
    assert!(
        !in_flight.add(&id(5)),
        "a subscribe still saving removes its row"
    );
    assert!(!d.claim(1, &id(6)));
    assert!(d.sign_out(a).is_empty());
    d.sign_out_all();
    assert!(d.tie_of(3).unwrap().ended());
}

#[test]
fn a_session_signed_out_during_its_handshake_ties_nothing() {
    let (d, live) = with_live(&[1]);
    // The watch was taken while it was live; the sign-out came before the bind.
    live.lock().unwrap().remove(&1);
    assert!(d.sign_out(SessionSerial(1)).is_empty());
    d.bind(7, Some(SessionSerial(1)));
    let tie = d.tie_of(7).unwrap();
    assert!(tie.ended(), "no open tie is rebuilt for it");
    assert!(!tie.add(&id(1)), "a subscribe on it removes its own row");
    assert!(!d.claim(7, &id(2)));
    assert!(d.state().ties.is_empty());
}

#[test]
fn ties_go_with_their_sessions_not_by_age() {
    // Session 1 (a phone) stays live while hundreds of others come and go.
    let (d, live) = with_live(&[1]);
    d.bind(1, Some(SessionSerial(1)));
    assert!(d.tie_of(1).unwrap().add(&id(1)));
    for n in 2..300u64 {
        live.lock().unwrap().insert(n);
        d.bind(n, Some(SessionSerial(n)));
        // Expired or evicted: no sign-out, its tie goes at the next bind.
        live.lock().unwrap().remove(&n);
    }
    assert!(d.state().ties.len() <= 2, "the dead ones were let go");
    assert_eq!(
        d.sign_out(SessionSerial(1)),
        [id(1)],
        "the oldest live one kept its tie"
    );
}

#[test]
fn naming_an_id_ties_it_only_when_no_live_session_holds_it() {
    let (d, live) = with_live(&[1, 2]);
    let (a, b) = (SessionSerial(1), SessionSerial(2));
    d.bind(1, Some(a));
    d.bind(2, Some(b));
    // A subscribed id(1); B names it (push.front, push.updatePrefs): not B's.
    assert!(d.tie_of(1).unwrap().add(&id(1)));
    assert!(!d.claim(2, &id(1)));
    assert!(d.sign_out(b).is_empty(), "B's sign-out leaves A's device");
    // Tied to no one (a restart): the first live session that names it gets it.
    assert!(d.claim(1, &id(2)));
    assert!(d.claim(1, &id(2)), "again, still its own");
    // A's session expired (no sign-out): its ids are free for the next one.
    live.lock().unwrap().insert(3);
    d.bind(3, Some(SessionSerial(3)));
    live.lock().unwrap().remove(&1);
    assert!(d.claim(3, &id(1)));
    let mut gone = d.sign_out(SessionSerial(3));
    gone.sort();
    assert_eq!(gone, [id(1)]);
    assert!(!d.claim(4, &id(3)), "an unbound connection ties nothing");
}
