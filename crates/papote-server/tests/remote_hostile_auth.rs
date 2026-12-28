//! Keys and sessions of the remote backend, attacked: a session taken for the key and the key for
//! a session, sessions after their end, expiry and eviction, odd spellings of both, many
//! `token.*` entries, and secrets in `Debug` and in refusal texts. Secrets are asserted on by
//! `contains` with a fixed message, never formatted into one.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::remote_harness::{KEY, TAURI};
use papote_server::auth::{Credential, Gate, Refusal, Token};
use papote_server::sessions::{MAX_SESSIONS, NowFn, SESSION_LIFE, Sessions};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// A clock the test moves.
fn clock() -> (NowFn, Arc<AtomicU64>) {
    let base = Instant::now();
    let ms = Arc::new(AtomicU64::new(0));
    let read = ms.clone();
    let now: NowFn = Arc::new(move || base + Duration::from_millis(read.load(Ordering::SeqCst)));
    (now, ms)
}

fn gate() -> (Gate, Arc<Sessions>, Arc<AtomicU64>) {
    let (now, ms) = clock();
    let sessions = Arc::new(Sessions::new(now));
    let gate = Gate {
        host: "h.example".into(),
        token: Token::parse(KEY).unwrap(),
        origins: vec!["https://h.example".into()],
        sessions: Some(sessions.clone()),
    };
    (gate, sessions, ms)
}

fn check(g: &Gate, protocols: &str) -> Result<Credential, Refusal> {
    g.check(
        Some("h.example"),
        Some("https://h.example"),
        Some(protocols),
    )
}

fn with(token: &str) -> String {
    ["papote.v1, token.", token].concat()
}

#[test]
fn a_session_lives_to_the_millisecond_before_twelve_hours_and_not_after() {
    let (g, sessions, ms) = gate();
    let s = sessions.create().unwrap();
    // A socket held open: only the twelve hours end it, not the idle limit.
    let _open = sessions.watch(&s).unwrap();
    ms.store(SESSION_LIFE.as_millis() as u64 - 1, Ordering::SeqCst);
    assert_eq!(check(&g, &with(&s)).unwrap(), Credential::Session);
    ms.store(SESSION_LIFE.as_millis() as u64, Ordering::SeqCst);
    assert_eq!(check(&g, &with(&s)).unwrap_err().status, 401);
    ms.store(u64::MAX / 2, Ordering::SeqCst);
    assert!(check(&g, &with(&s)).is_err());
    assert!(
        !sessions.end(&s),
        "an expired session is not ended, it is gone"
    );
}

#[test]
fn an_ended_or_evicted_session_opens_nothing_and_the_others_live() {
    let (g, sessions, _) = gate();
    let all: Vec<String> = (0..MAX_SESSIONS + 1)
        .map(|_| sessions.create().unwrap())
        .collect();
    assert_eq!(sessions.len(), MAX_SESSIONS);
    assert!(check(&g, &with(&all[0])).is_err(), "the oldest was evicted");
    assert!(
        !sessions.end(&all[0]),
        "an evicted session cannot be ended again"
    );
    for s in &all[1..] {
        assert!(check(&g, &with(s)).is_ok());
    }
    assert!(sessions.end(&all[5]));
    assert!(check(&g, &with(&all[5])).is_err());
    assert!(check(&g, &with(&all[6])).is_ok(), "ending one ends only it");
}

#[test]
fn a_session_is_not_the_key_and_the_key_is_not_a_session() {
    let (_, sessions, _) = gate();
    let s = sessions.create().unwrap();
    assert!(!sessions.is_live(KEY), "the key is not a session");
    assert!(!sessions.end(KEY), "the key does not end a session");
    assert!(sessions.is_live(&s), "and it ended none");
    // A gate without sessions (the local sidecar) takes a session value for nothing.
    let local = Gate::local(4100, Token::parse(KEY).unwrap(), vec![TAURI.into()]);
    let r = local.check(Some("127.0.0.1:4100"), Some(TAURI), Some(&with(&s)));
    assert_eq!(r.unwrap_err().status, 401);
    // With the key's own shape (64 hex) a session is no key.
    assert_eq!(s.len(), KEY.len());
    assert_ne!(s, KEY);
}

/// A live session that holds a letter, so that its upper-case spelling is another value: a draw
/// of 64 digits and no letter is rare (one in 10^13), and here it is drawn again.
fn session_with_a_letter(sessions: &Sessions) -> String {
    loop {
        let s = sessions.create().unwrap();
        if s.bytes().any(|b| b.is_ascii_lowercase()) {
            return s;
        }
    }
}

/// `s` with one character replaced by the Cyrillic lookalike of `a`: its first `a`, or its first
/// character when it holds none (one session in sixty), so the result is never `s` itself.
fn lookalike(s: &str) -> String {
    let at = s.find('a').unwrap_or(0);
    [&s[..at], "\u{0430}", &s[at + 1..]].concat()
}

#[test]
fn the_lookalike_of_a_session_is_never_the_session() {
    for s in ["0a1a", "a000", "000a", "0123", "f"] {
        let near = lookalike(s);
        assert_ne!(near, s);
        assert_eq!(near.chars().count(), s.chars().count());
        assert_eq!(near.matches('\u{0430}').count(), 1);
    }
}

#[test]
fn near_misses_of_a_session_and_of_the_key_are_refused() {
    let (g, sessions, _) = gate();
    let s = session_with_a_letter(&sessions);
    let upper = s.to_uppercase();
    let mut near: Vec<String> = vec![
        s[..63].into(),
        s[..32].into(),
        s[1..].into(),
        format!("{s}0"),
        format!("0{s}"),
        format!("{s}{s}"),
        upper,
        format!("{s}\0"),
        format!("\u{ff}{s}"),
        format!("{s}\u{200b}"),
        lookalike(&s),
        String::new(),
        "0".repeat(64),
    ];
    near.push(format!("{KEY}0"));
    near.push(KEY[..63].to_owned());
    near.push(KEY.to_uppercase());
    // Each one differs from the session and from the key, whatever was drawn: a near miss that
    // is the credential itself would be accepted, rightly, and fail the loop below.
    assert!(
        near.iter()
            .all(|n| n.as_str() != s.as_str() && n.as_str() != KEY),
        "a near miss is the credential itself"
    );
    for n in &near {
        let r = check(&g, &with(n));
        assert!(
            matches!(&r, Err(e) if e.status == 401 && e.bad_credential),
            "a near miss of {} bytes was accepted or mislabelled",
            n.len()
        );
    }
    // The shape of the prefix itself.
    for protocols in [
        format!("papote.v1, Token.{s}"),
        format!("papote.v1, TOKEN.{KEY}"),
        format!("papote.v1, token .{s}"),
        format!("papote.v1, token.\t{s}\u{0}"),
        format!("papote.v1, xtoken.{s}"),
        format!("papote.v1; token.{s}"),
        format!("papote.v1 token.{s}"),
        format!("token.{s}"),
        "papote.v1".to_owned(),
    ] {
        assert!(check(&g, &protocols).is_err(), "{}", protocols.len());
    }
}

#[test]
fn many_token_entries_with_one_right_and_the_rest_wrong() {
    let (g, sessions, _) = gate();
    let s = sessions.create().unwrap();
    let wrong = |i: usize| format!("token.{i:064x}");
    // More than two `token.*` entries are refused unread, the right one wherever it is, and are
    // ONE failure of the address, never in the global total: a handshake is not a way to make
    // many guesses, nor a cheap way to lock anyone out.
    for right in [format!("token.{KEY}"), format!("token.{s}")] {
        for at in [0, 1, 2] {
            let mut entries: Vec<String> = (0..2).map(wrong).collect();
            entries.insert(at, right.clone());
            let protocols = format!("papote.v1, {}", entries.join(", "));
            let refused = check(&g, &protocols).unwrap_err();
            assert!(refused.status == 401 && refused.bad_credential, "at {at}");
            assert_eq!((refused.failures, refused.ip_only), (1, true));
        }
    }
    // One right entry beside one wrong one opens, and the wrong one is not a failure.
    let protocols = format!("papote.v1, {}, token.{s}", wrong(1));
    assert!(check(&g, &protocols).is_ok());
    // The key is no credential here, beside a wrong entry or alone: two failures, none opens.
    let protocols = format!("papote.v1, {}, token.{KEY}", wrong(1));
    assert_eq!(check(&g, &protocols).unwrap_err().failures, 2);
    // Wrong guesses are one failure each, up to the two allowed, and 1000 are still just one.
    let two = format!("papote.v1, {}, {}", wrong(1), wrong(2));
    assert_eq!(check(&g, &two).unwrap_err().failures, 2);
    let all_wrong: Vec<String> = (0..1000).map(wrong).collect();
    let protocols = format!("papote.v1, {}", all_wrong.join(", "));
    let refused = check(&g, &protocols).unwrap_err();
    assert!(refused.status == 401 && refused.failures == 1 && refused.ip_only);
    // A thousand copies of the right one are refused too; so is a megabyte of commas.
    let copies = format!(
        "papote.v1, {}",
        vec![format!("token.{KEY}"); 1000].join(", ")
    );
    assert_eq!(check(&g, &copies).unwrap_err().status, 401);
    let huge = format!("papote.v1{}", ",".repeat(1 << 20));
    assert!(check(&g, &huge).is_err());
    let huge = format!("papote.v1, token.{}", "a".repeat(1 << 20));
    assert!(check(&g, &huge).is_err());
    // A wrong entry after a right one does not undo it.
    assert!(
        check(
            &g,
            &format!("papote.v1, token.{s}, token.{}", "1".repeat(64))
        )
        .is_ok()
    );
    // A key entry beside a live session: the session opens, the key adds nothing (the gate
    // knows nothing of the limiter).
    let both = format!("papote.v1, token.{KEY}, token.{s}");
    assert_eq!(check(&g, &both).unwrap(), Credential::Session);
}

#[test]
fn sessions_made_from_many_threads_are_all_distinct_and_capped() {
    let (_, sessions, _) = gate();
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let sessions = sessions.clone();
            std::thread::spawn(move || {
                (0..50)
                    .map(|_| sessions.create().unwrap())
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let mut made: Vec<String> = threads
        .into_iter()
        .flat_map(|t| t.join().unwrap())
        .collect();
    assert!(sessions.len() <= MAX_SESSIONS);
    assert_eq!(sessions.len(), MAX_SESSIONS);
    made.sort();
    let before = made.len();
    made.dedup();
    assert_eq!(made.len(), before, "two sessions had one value");
    assert!(made.iter().all(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }));
    let live = made.iter().filter(|s| sessions.is_live(s)).count();
    assert_eq!(live, MAX_SESSIONS);
}

#[test]
fn no_debug_and_no_refusal_holds_the_key_or_a_session() {
    let (g, sessions, _) = gate();
    let s = sessions.create().unwrap();
    let wrong = "ab".repeat(32);
    let show = |v: &dyn std::fmt::Debug| format!("{v:?}");
    let shown = [
        format!("{g:?}"),
        format!("{sessions:?}"),
        show(&g.token),
        format!("{:?}", Token::parse(KEY)),
        format!("{:?}", Token::parse("nothex").unwrap_err()),
    ];
    for text in &shown {
        assert!(
            !text.contains(KEY) && !text.contains(&s),
            "a Debug shows a secret"
        );
    }
    let refusals = vec![
        check(&g, &with(&wrong)),
        check(&g, &with(&format!("{KEY}0"))),
        check(&g, "papote.v1"),
        g.check(
            Some("evil.example"),
            Some("https://h.example"),
            Some(&with(KEY)),
        ),
        g.check(
            Some("h.example"),
            Some("https://evil.example"),
            Some(&with(&s)),
        ),
        g.check(None, None, Some(&with(KEY))),
    ];
    for r in refusals {
        let e = r.unwrap_err();
        let text = format!("{} {e:?}", e.reason);
        assert!(!text.contains(&wrong));
        assert!(
            !text.contains(KEY) && !text.contains(&s),
            "a refusal shows a secret"
        );
    }
    // An attacker-chosen Host or Origin is quoted for the log, but escaped: no line break.
    let e = g
        .check(Some("a\r\nFAKE: line"), Some("https://h.example"), None)
        .unwrap_err();
    assert!(
        !e.reason.contains(['\r', '\n']),
        "a header value forged a log line"
    );
    let e = g
        .check(Some("h.example"), Some("https://x\r\nFAKE: line"), None)
        .unwrap_err();
    assert!(!e.reason.contains(['\r', '\n']));
}
