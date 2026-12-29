use super::test_clock::TestClock;
use super::*;

fn store() -> (Sessions, TestClock) {
    let clock = TestClock::new();
    (Sessions::new(clock.now_fn()), clock)
}

#[test]
fn a_session_is_64_lowercase_hex_and_unique() {
    let (s, _) = store();
    let a = s.create().unwrap();
    let b = s.create().unwrap();
    assert!(looks_like_session(&a) && looks_like_session(&b));
    assert_ne!(a, b);
    assert!(s.is_live(&a) && s.is_live(&b));
    assert!(!s.is_live(&"0".repeat(64)));
    assert!(!s.is_live(""));
    assert!(!s.is_live(&a[..63]));
}

#[test]
fn only_a_sign_out_is_told_never_an_expiry_or_an_eviction() {
    let (s, clock) = store();
    let told: Arc<Mutex<Vec<SignedOut>>> = Arc::default();
    let into = told.clone();
    s.on_sign_out(Arc::new(move |what| into.lock().unwrap().push(what)));
    let a = s.create().unwrap();
    let b = s.create().unwrap();
    let (sa, sb) = (s.watch(&a).unwrap().serial(), s.watch(&b).unwrap().serial());
    assert_ne!(sa, sb);
    assert!(s.end(&a));
    assert!(!s.end(&a), "a second sign-out is no sign-out");
    assert_eq!(*told.lock().unwrap(), [SignedOut::One(sa)]);
    // Past its life: gone, and nothing told.
    clock.advance(SESSION_LIFE);
    assert!(!s.end(&b));
    for _ in 0..=MAX_SESSIONS {
        s.create().unwrap();
    }
    assert_eq!(told.lock().unwrap().len(), 1);
    s.end_all();
    assert_eq!(told.lock().unwrap().last(), Some(&SignedOut::All));
}

#[test]
fn a_serial_is_live_until_its_sign_out_eviction_or_expiry() {
    let (s, clock) = store();
    let serial_of = |v: &str| s.watch(v).unwrap().serial();
    let (a, b, c) = (
        s.create().unwrap(),
        s.create().unwrap(),
        s.create().unwrap(),
    );
    let (sa, sb, sc) = (serial_of(&a), serial_of(&b), serial_of(&c));
    assert!(s.is_serial_live(sa) && s.is_serial_live(sb) && s.is_serial_live(sc));
    assert!(s.end(&a));
    assert!(!s.is_serial_live(sa), "signed out");
    assert!(s.is_serial_live(sb));
    for _ in 0..MAX_SESSIONS - 1 {
        s.create().unwrap();
    }
    assert!(!s.is_serial_live(sb), "evicted");
    assert!(s.is_serial_live(sc));
    clock.advance(SESSION_LIFE);
    assert!(!s.is_serial_live(sc), "expired");
}

#[tokio::test]
async fn a_watch_ends_with_the_sign_out_and_with_the_eviction() {
    let (s, _) = store();
    let a = s.create().unwrap();
    let watch = s.watch(&a).expect("live");
    assert!(s.watch(&"0".repeat(64)).is_none());
    assert!(s.end(&a));
    tokio::time::timeout(Duration::from_secs(5), watch.ended())
        .await
        .expect("sign-out ends the watch");
    // The seventeenth session drops the first, and its watch ends too.
    let first = s.create().unwrap();
    let watch = s.watch(&first).unwrap();
    for _ in 0..MAX_SESSIONS {
        s.create().unwrap();
    }
    tokio::time::timeout(Duration::from_secs(5), watch.ended())
        .await
        .expect("eviction ends the watch");
}

#[tokio::test]
async fn a_watch_ends_when_the_twelve_hours_are_over() {
    let (s, clock) = store();
    let a = s.create().unwrap();
    clock.advance(Duration::from_secs(60 * 60));
    // The watch is set to the time the session has left.
    let watch = s.watch(&a).unwrap();
    assert_eq!(watch.left, SESSION_LIFE - Duration::from_secs(60 * 60));
    // A watch with a short time left, its session still kept, ends by the timer alone.
    let (_kept, gone) = watch::channel(());
    let short = SessionWatch {
        serial: SessionSerial(0),
        gone,
        left: Duration::from_millis(50),
        _open: None,
    };
    tokio::time::timeout(Duration::from_secs(5), short.ended())
        .await
        .expect("the watch ends with the session's life");
    assert_eq!(
        s.time_left(&a),
        Some(SESSION_LIFE - Duration::from_secs(60 * 60))
    );
    clock.advance(SESSION_LIFE);
    assert_eq!(s.time_left(&a), None);
    assert!(s.watch(&a).is_none());
}

#[test]
fn a_session_lives_twelve_hours_from_its_creation_whatever_its_use() {
    let (s, clock) = store();
    let a = s.create().unwrap();
    // A socket held open the whole time: no idle end, only the twelve hours.
    let _open = s.watch(&a).unwrap();
    clock.advance(SESSION_LIFE - Duration::from_secs(1));
    assert!(s.is_live(&a), "used late, still live");
    clock.advance(Duration::from_secs(1));
    assert!(!s.is_live(&a), "the use did not extend it");
}

#[test]
fn the_seventeenth_session_evicts_the_oldest() {
    let (s, clock) = store();
    let all: Vec<String> = (0..MAX_SESSIONS)
        .map(|_| {
            clock.advance(Duration::from_secs(1));
            s.create().unwrap()
        })
        .collect();
    assert!(all.iter().all(|v| s.is_live(v)));
    let newest = s.create().unwrap();
    assert_eq!(s.len(), MAX_SESSIONS);
    assert!(!s.is_live(&all[0]), "the oldest went");
    assert!(all[1..].iter().all(|v| s.is_live(v)) && s.is_live(&newest));
}

#[test]
fn expired_sessions_are_dropped_when_a_new_one_is_made() {
    let (s, clock) = store();
    s.create().unwrap();
    s.create().unwrap();
    clock.advance(SESSION_LIFE);
    let fresh = s.create().unwrap();
    assert_eq!(s.len(), 1);
    assert!(s.is_live(&fresh) && !s.is_empty());
}

#[test]
fn ending_a_session_ends_only_it_and_only_once() {
    let (s, _) = store();
    let (a, b) = (s.create().unwrap(), s.create().unwrap());
    assert!(!s.end(&"1".repeat(64)));
    assert!(s.end(&a));
    assert!(!s.end(&a));
    assert!(!s.is_live(&a) && s.is_live(&b));
}

const HOUR: Duration = Duration::from_secs(60 * 60);

#[test]
fn a_session_with_no_socket_and_no_probe_ends_after_four_hours() {
    let (s, clock) = store();
    let a = s.create().unwrap();
    clock.advance(SESSION_IDLE - Duration::from_secs(1));
    assert!(s.is_live(&a));
    clock.advance(Duration::from_secs(1));
    assert!(!s.is_live(&a), "idle for four hours");
    assert!(s.time_left(&a).is_none() && s.watch(&a).is_none());
    assert!(!s.end(&a), "an idle session is not one to sign out");
}

#[test]
fn a_probe_keeps_a_session_alive_but_not_past_the_twelve_hours() {
    let (s, clock) = store();
    let a = s.create().unwrap();
    for _ in 0..2 {
        clock.advance(3 * HOUR);
        assert!(s.time_left(&a).is_some(), "the probe finds it");
    }
    clock.advance(3 * HOUR);
    assert!(s.is_live(&a), "nine hours on, probed three hours ago");
    assert!(s.time_left(&a).is_some());
    clock.advance(3 * HOUR);
    assert!(
        !s.is_live(&a),
        "probed, but the twelve hours are the maximum"
    );
}

#[test]
fn an_open_socket_keeps_a_session_alive_and_its_close_starts_the_idle_time() {
    let (s, clock) = store();
    let a = s.create().unwrap();
    let watch = s.watch(&a).unwrap();
    clock.advance(6 * HOUR);
    assert!(s.is_live(&a), "a socket is open");
    drop(watch);
    clock.advance(SESSION_IDLE - Duration::from_secs(1));
    assert!(s.is_live(&a), "idle since the close, not since the start");
    clock.advance(Duration::from_secs(1));
    assert!(!s.is_live(&a));
}

#[test]
fn a_failed_probe_of_another_value_keeps_nothing_alive() {
    let (s, clock) = store();
    let a = s.create().unwrap();
    clock.advance(3 * HOUR);
    assert!(s.time_left(&"0".repeat(64)).is_none());
    clock.advance(HOUR);
    assert!(!s.is_live(&a));
}

#[tokio::test]
async fn ending_every_session_ends_their_watches_and_counts_the_live_ones() {
    let (s, clock) = store();
    let (a, b) = (s.create().unwrap(), s.create().unwrap());
    let stale = s.create().unwrap();
    let (wa, wb) = (s.watch(&a).unwrap(), s.watch(&b).unwrap());
    // The third idled out before the others were used.
    clock.advance(SESSION_IDLE);
    assert!(!s.is_live(&stale));
    assert_eq!(s.end_all(), 2);
    assert!(s.is_empty());
    for watch in [wa, wb] {
        tokio::time::timeout(Duration::from_secs(5), watch.ended())
            .await
            .expect("signing out everywhere ends the watch");
    }
    assert_eq!(s.end_all(), 0);
}

#[test]
fn comparison_is_exact() {
    assert!(constant_time_eq("abc", "abc"));
    assert!(!constant_time_eq("abc", "abd"));
    assert!(!constant_time_eq("abc", "abcd"));
    assert!(!constant_time_eq("", "a"));
    assert!(constant_time_eq("", ""));
    assert!(!looks_like_session(&"A".repeat(64)) && !looks_like_session(&"a".repeat(63)));
}

#[test]
fn a_session_is_never_shown() {
    let (s, _) = store();
    let a = s.create().unwrap();
    assert!(!format!("{s:?}").contains(&a));
}
