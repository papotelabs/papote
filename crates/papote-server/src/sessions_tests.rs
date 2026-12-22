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
        gone,
        left: Duration::from_millis(50),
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
