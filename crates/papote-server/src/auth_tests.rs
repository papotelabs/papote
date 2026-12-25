use super::*;
use crate::sessions::SESSION_LIFE;
use crate::sessions::test_clock::TestClock;
use std::time::Duration;

const T: &str = "0123456789abcdef0123456789abcdef";
const TAURI: &str = "http://tauri.localhost";
const PUBLIC: &str = "https://papote.example.com";

fn local_gate() -> Gate {
    Gate::local(4100, Token::parse(T).unwrap(), vec![TAURI.into()])
}

fn remote_gate() -> (Gate, Arc<Sessions>, TestClock) {
    let clock = TestClock::new();
    let sessions = Arc::new(Sessions::new(clock.now_fn()));
    let gate = Gate {
        host: "papote.example.com".into(),
        token: Token::parse(T).unwrap(),
        origins: vec![TAURI.into(), PUBLIC.into()],
        sessions: Some(sessions.clone()),
    };
    (gate, sessions, clock)
}

fn protocols(token: &str) -> String {
    [PROTOCOL, ", ", TOKEN_PREFIX, token].concat()
}

#[test]
fn a_key_file_saved_with_a_byte_order_mark_is_read() {
    let with_bom = format!("\u{feff}{T}\r\n");
    assert_eq!(Token::parse(&with_bom), Token::parse(T));
    assert!(Token::parse("\u{feff}").is_err());
    assert!(Token::parse(&format!("\u{feff}\u{feff}{T}")).is_err());
}

#[test]
fn each_wrong_entry_is_a_failure_and_more_than_two_are_one_failure_of_the_address() {
    let (g, sessions, _) = remote_gate();
    let s = sessions.create().unwrap();
    let wrong = |c: char| [TOKEN_PREFIX, c.to_string().repeat(64).as_str()].concat();
    let check = |p: String| g.check(Some("papote.example.com"), Some(PUBLIC), Some(&p));
    let one = check(format!("{PROTOCOL}, {}", wrong('a'))).unwrap_err();
    assert_eq!((one.status, one.failures, one.ip_only), (401, 1, false));
    let two = check(format!("{PROTOCOL}, {}, {}", wrong('a'), wrong('b'))).unwrap_err();
    assert_eq!((two.status, two.failures, two.ip_only), (401, 2, false));
    // Three or more is a crafted request: ONE failure, of the address only, however many.
    let three = check(format!(
        "{PROTOCOL}, {}, {}, {}",
        wrong('a'),
        wrong('b'),
        wrong('c')
    ));
    let three = three.unwrap_err();
    assert!(three.bad_credential && three.status == 401);
    assert_eq!((three.failures, three.ip_only), (1, true));
    // Even the right ones, when there are more than two.
    let right = format!(
        "{PROTOCOL}, {TOKEN_PREFIX}{T}, {TOKEN_PREFIX}{s}, {}",
        wrong('a')
    );
    let refused = check(right).unwrap_err();
    assert_eq!((refused.failures, refused.ip_only), (1, true));
    let many = (0..1000).map(|_| wrong('d')).collect::<Vec<_>>().join(", ");
    let refused = check(format!("{PROTOCOL}, {many}")).unwrap_err();
    assert_eq!((refused.failures, refused.ip_only), (1, true));
    // None at all is one failure of the usual kind.
    let none = check(PROTOCOL.to_owned()).unwrap_err();
    assert_eq!((none.failures, none.ip_only), (1, false));
}

#[test]
fn the_session_that_opened_a_socket_is_found_among_its_entries() {
    let (g, sessions, _) = remote_gate();
    let s = sessions.create().unwrap();
    let p = [PROTOCOL, ", ", TOKEN_PREFIX, s.as_str()].concat();
    assert!(g.watch_session(Some(&p)).is_some());
    assert!(
        g.watch_session(Some(&protocols(T))).is_none(),
        "the key is no session"
    );
    assert!(g.watch_session(None).is_none());
    assert!(local_gate().watch_session(Some(&p)).is_none());
}

#[test]
fn local_accepts_the_right_headers() {
    let p = protocols(T);
    let ok = local_gate().check(Some("127.0.0.1:4100"), Some(TAURI), Some(&p));
    assert_eq!(ok, Ok(Credential::Key));
}

#[test]
fn local_refuses_host_origin_and_token() {
    let g = local_gate();
    let p = protocols(T);
    let check = |host, origin, p: &str| g.check(host, origin, Some(p)).unwrap_err();
    assert_eq!(check(Some("localhost:4100"), Some(TAURI), &p).status, 403);
    assert_eq!(check(Some("127.0.0.1:4101"), Some(TAURI), &p).status, 403);
    assert_eq!(check(None, Some(TAURI), &p).status, 403);
    let evil = check(Some("127.0.0.1:4100"), Some("https://evil.example"), &p);
    assert_eq!(evil.status, 403);
    assert_eq!(check(Some("127.0.0.1:4100"), None, &p).status, 403);
    // The public origin is not accepted by a local gate.
    assert_eq!(check(Some("127.0.0.1:4100"), Some(PUBLIC), &p).status, 403);
    let wrong = protocols(&T.replace('0', "1"));
    let refused = check(Some("127.0.0.1:4100"), Some(TAURI), &wrong);
    assert_eq!(refused.status, 401);
    assert!(refused.bad_credential);
    assert!(!refused.reason.contains(T));
    let bare = [TOKEN_PREFIX, T].concat();
    let bare = check(Some("127.0.0.1:4100"), Some(TAURI), &bare);
    assert_eq!(bare.status, 401);
    // Host and Origin failures are not credential failures.
    assert!(!check(Some("x"), Some(TAURI), &p).bad_credential);
}

#[test]
fn remote_host_is_the_public_authority_and_origins_are_tauri_plus_public() {
    let (g, sessions, _) = remote_gate();
    let p = protocols(&sessions.create().unwrap());
    let ok = |host, origin| g.check(host, origin, Some(&p));
    assert_eq!(
        ok(Some("papote.example.com"), Some(PUBLIC)),
        Ok(Credential::Session)
    );
    assert_eq!(
        ok(Some("papote.example.com"), Some(TAURI)),
        Ok(Credential::Session)
    );
    assert_eq!(
        ok(Some("PAPOTE.example.com"), Some(PUBLIC)),
        Ok(Credential::Session)
    );
    assert_eq!(
        ok(Some("127.0.0.1:4100"), Some(PUBLIC)).unwrap_err().status,
        403
    );
    assert_eq!(
        ok(Some("papote.example.com:443"), Some(PUBLIC))
            .unwrap_err()
            .status,
        403
    );
    assert_eq!(
        ok(Some("papote.example.com"), Some("https://evil.example"))
            .unwrap_err()
            .status,
        403
    );
    assert_eq!(
        ok(
            Some("papote.example.com"),
            Some("http://papote.example.com")
        )
        .unwrap_err()
        .status,
        403
    );
    assert_eq!(
        ok(Some("evil.example"), Some(PUBLIC)).unwrap_err().status,
        403
    );
}

#[test]
fn a_live_session_opens_a_socket_and_an_ended_or_expired_one_does_not() {
    let (g, sessions, clock) = remote_gate();
    let s = sessions.create().unwrap();
    let p = protocols(&s);
    let go = || g.check(Some("papote.example.com"), Some(PUBLIC), Some(&p));
    assert_eq!(go(), Ok(Credential::Session));
    // Held open, so only the twelve hours end it (the idle end has its own tests).
    let _open = sessions.watch(&s).unwrap();
    clock.advance(SESSION_LIFE - Duration::from_secs(1));
    assert_eq!(go(), Ok(Credential::Session));
    clock.advance(Duration::from_secs(2));
    assert_eq!(go().unwrap_err().status, 401);
    let s2 = sessions.create().unwrap();
    assert!(sessions.end(&s2));
    let p2 = protocols(&s2);
    let ended = g.check(Some("papote.example.com"), Some(PUBLIC), Some(&p2));
    assert_eq!(ended.unwrap_err().status, 401);
}

#[test]
fn a_session_is_not_taken_by_a_local_gate_without_sessions() {
    let g = local_gate();
    let p = protocols(&"ab".repeat(32));
    let refused = g.check(Some("127.0.0.1:4100"), Some(TAURI), Some(&p));
    assert_eq!(refused.unwrap_err().status, 401);
}

#[test]
fn the_gate_never_refuses_a_right_credential_and_a_wrong_one_is_a_counted_401() {
    // The gate knows nothing of the rate limiter: the key (local) and a live session (remote)
    // open it, the same way every time, and a wrong one is always a 401 that counts (the front
    // door turns it into a 429 while the address or everyone is throttled).
    let (g, sessions, _) = remote_gate();
    let s = sessions.create().unwrap();
    for _ in 0..3 {
        let key = protocols(T);
        let ok = local_gate().check(Some("127.0.0.1:4100"), Some(TAURI), Some(&key));
        assert_eq!(ok, Ok(Credential::Key));
        let session = protocols(&s);
        let ok = g.check(Some("papote.example.com"), Some(PUBLIC), Some(&session));
        assert_eq!(ok, Ok(Credential::Session));
    }
    let wrong = protocols(&"1".repeat(64));
    let refused = g
        .check(Some("papote.example.com"), Some(PUBLIC), Some(&wrong))
        .unwrap_err();
    assert!(refused.status == 401 && refused.bad_credential);
}

#[test]
fn a_remote_backend_refuses_the_key_on_a_socket_as_a_counted_wrong_credential() {
    let (g, sessions, _) = remote_gate();
    let s = sessions.create().unwrap();
    let check = |p: String| g.check(Some("papote.example.com"), Some(PUBLIC), Some(&p));
    for origin in [PUBLIC, TAURI] {
        let key = protocols(T);
        let refused = g
            .check(Some("papote.example.com"), Some(origin), Some(&key))
            .unwrap_err();
        assert!(refused.status == 401 && refused.bad_credential);
        assert_eq!((refused.failures, refused.ip_only), (1, false));
        assert!(!refused.reason.contains(T));
    }
    // The key beside a live session adds nothing: the session opens it. Alone it counts once.
    let both = format!("{PROTOCOL}, {TOKEN_PREFIX}{T}, {TOKEN_PREFIX}{s}");
    assert_eq!(check(both), Ok(Credential::Session));
    let key_only = check(protocols(T)).unwrap_err();
    assert_eq!(key_only.failures, 1);
    assert!(g.watch_session(Some(&protocols(T))).is_none());
}

#[test]
fn a_key_that_is_plainly_not_random_is_known() {
    let weak = |t: &str| Token::parse(t).unwrap().is_plainly_not_random();
    assert!(weak(&"0".repeat(32)));
    assert!(weak(&"ab".repeat(16)));
    assert!(
        !weak(&"0123456789abcdef".repeat(4)),
        "a block of 16 is past the rule"
    );
    assert!(weak(&"12345678".repeat(8)));
    assert!(
        weak(&format!("{}{}", "a".repeat(30), "bc")),
        "two digits only"
    );
    // Eight different digits, no short block repeated to the end: passes.
    assert!(!weak("0123456789abcdefaf19b7c3d5e2480f"));
    assert!(
        !weak(&format!("{}9", "12345678".repeat(4))),
        "the block breaks at the end"
    );
}

#[test]
fn tokens_are_hex_and_hidden() {
    assert!(Token::parse("short").is_err());
    assert!(Token::parse(&T.to_uppercase()).is_err());
    assert_eq!(format!("{:?}", Token::parse(T).unwrap()), "Token([hidden])");
    let (g, sessions, _) = remote_gate();
    let s = sessions.create().unwrap();
    let shown = format!("{g:?} {sessions:?}");
    assert!(!shown.contains(T) && !shown.contains(&s));
}
