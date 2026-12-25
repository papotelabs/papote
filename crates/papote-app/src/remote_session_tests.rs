//! The session trade, against a small HTTP server of a test's own standing in for the remote
//! backend (the app itself refuses plain HTTP). Keys and sessions are compared, never formatted
//! into a message.

use super::*;
use crate::remote_address::parse_address;
use crate::remote_http_testing::{Reply, Server, answer, grant};
use crate::remote_testing::{hex_key, key};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;

fn address() -> Address {
    parse_address("https://papote.example:8443").unwrap()
}

/// A loader of key `seed`, and how many times it was asked.
fn loader(seed: u8) -> (KeyLoader, Arc<AtomicUsize>) {
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    let load: KeyLoader = Box::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
        Ok(key(seed))
    });
    (load, asked)
}

fn sessions(server: &Server, fresh: Duration) -> Sessions {
    Sessions::for_tests(&server.base, fresh)
}

/// Whether neither the key nor a session is in the error's text, Debug or JSON.
fn clean(error: &RemoteError) -> bool {
    let shown = format!("{error:?} {}", serde_json::to_string(error).unwrap());
    !shown.contains(&hex_key(1)) && !shown.contains(&hex_key(9)) && !shown.contains(&hex_key(10))
}

#[tokio::test]
async fn the_key_is_traded_for_a_session_posted_the_way_the_server_expects() {
    let server = Server::start(|_| grant(9, 3600)).await;
    let s = sessions(&server, FRESH);
    let (load, _) = loader(1);
    let got = s.session(&address(), load, false).await.unwrap();
    assert_eq!(got.as_str(), hex_key(9));
    let hits = server.hits();
    assert_eq!(hits.len(), 1);
    let post = &hits[0];
    assert_eq!(
        (post.method.as_str(), post.path.as_str()),
        ("POST", "/papote/session")
    );
    // The saved address's own origin, and the key as JSON.
    assert_eq!(post.headers["origin"], "https://papote.example:8443");
    assert_eq!(post.headers["content-type"], "application/json");
    assert_eq!(post.body, format!("{{\"key\":\"{}\"}}", hex_key(1)));
    assert!(
        !format!("{s:?}").contains(&hex_key(9)),
        "Debug shows the session"
    );
}

#[tokio::test]
async fn each_answer_of_the_server_is_told_apart() {
    let cases: Vec<(Reply, Kind, Option<u64>)> = vec![
        (answer(401, ""), Kind::WrongKey, None),
        (
            Reply::Answer {
                status: 429,
                headers: vec![("Retry-After", "7".into())],
                body: String::new(),
            },
            Kind::TooMany,
            Some(7),
        ),
        (answer(429, ""), Kind::TooMany, None),
        (answer(500, ""), Kind::Unexpected, None),
        (answer(403, "{}"), Kind::Unexpected, None),
        // A redirect is not followed.
        (
            Reply::Answer {
                status: 302,
                headers: vec![("Location", "http://127.0.0.1:1/".into())],
                body: String::new(),
            },
            Kind::Unexpected,
            None,
        ),
        (answer(200, "not json"), Kind::Unexpected, None),
        (
            answer(200, "{\"session\":\"abc\",\"expiresIn\":60}"),
            Kind::Unexpected,
            None,
        ),
        (grant(9, 0), Kind::Unexpected, None),
        (answer(200, &"x".repeat(10_000)), Kind::Unexpected, None),
        (Reply::HangUp, Kind::Unreachable, None),
    ];
    for (reply, kind, retry) in cases {
        let reply = Mutex::new(Some(reply));
        let server =
            Server::start(move |_| reply.lock().unwrap().take().unwrap_or(Reply::HangUp)).await;
        let s = sessions(&server, FRESH);
        let (load, _) = loader(1);
        let error = s.session(&address(), load, false).await.unwrap_err();
        assert_eq!((error.kind, error.retry_after_s), (kind, retry), "{kind:?}");
        assert!(!error.message.is_empty() && clean(&error), "{kind:?}");
    }
    // Nothing listens: unreachable too.
    let closed = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let (load, _) = loader(1);
    let error = Sessions::for_tests(&base, FRESH)
        .session(&address(), load, false)
        .await
        .unwrap_err();
    assert_eq!(error.kind, Kind::Unreachable, "{}", error.message);
    assert!(clean(&error));
}

#[tokio::test]
async fn production_sessions_refuse_plain_http() {
    let server = Server::start(|_| grant(9, 3600)).await;
    let s = Sessions {
        base: Some(server.base.clone()),
        ..Sessions::default()
    };
    let (load, _) = loader(1);
    let error = s.session(&address(), load, false).await.unwrap_err();
    assert_eq!(error.kind, Kind::Unreachable);
    assert_eq!(server.hits().len(), 0, "a request went out over http");
}

#[tokio::test]
async fn calls_at_once_share_one_trade() {
    let server = Server::start(|_| grant(9, 3600)).await;
    let s = Arc::new(sessions(&server, FRESH));
    let asked = Arc::new(AtomicUsize::new(0));
    let calls: Vec<_> = (0..8)
        .map(|_| {
            let (s, count) = (s.clone(), asked.clone());
            tokio::spawn(async move {
                let load: KeyLoader = Box::new(move || {
                    count.fetch_add(1, Ordering::SeqCst);
                    Ok(key(1))
                });
                s.session(&address(), load, false).await
            })
        })
        .collect();
    for call in calls {
        let got = call.await.unwrap().unwrap();
        assert_eq!(got.as_str(), hex_key(9));
    }
    assert_eq!(server.count("POST"), 1, "the key was posted more than once");
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_session_held_is_checked_and_reused_and_a_dead_one_is_traded_again() {
    let live = Arc::new(AtomicUsize::new(1));
    let state = live.clone();
    let server = Server::start(move |hit| match hit.method.as_str() {
        "POST" => grant(9 + state.load(Ordering::SeqCst) as u8 - 1, 3600),
        _ if state.load(Ordering::SeqCst) == 1 => answer(200, "{}"),
        _ => answer(401, ""),
    })
    .await;
    // Zero: every call asks the server about the session it holds.
    let s = sessions(&server, Duration::ZERO);
    let (load, asked) = loader(1);
    let first = s.session(&address(), load, false).await.unwrap();
    let (load, _) = loader(1);
    let again = s.session(&address(), load, false).await.unwrap();
    assert_eq!(
        (first.as_str(), again.as_str()),
        (hex_key(9).as_str(), hex_key(9).as_str())
    );
    assert_eq!((server.count("POST"), server.count("GET")), (1, 1));
    let check = &server.hits()[1];
    assert_eq!(check.path, "/papote/session");
    assert_eq!(
        check.headers["authorization"],
        format!("Bearer {}", hex_key(9))
    );
    assert_eq!(
        asked.load(Ordering::SeqCst),
        1,
        "the key was read for a live session"
    );

    // The server forgot it: a new trade.
    live.store(2, Ordering::SeqCst);
    let (load, _) = loader(1);
    let next = s.session(&address(), load, false).await.unwrap();
    assert_eq!(next.as_str(), hex_key(10));
    assert_eq!(server.count("POST"), 2);
}

#[tokio::test]
async fn a_session_confirmed_a_moment_ago_is_not_asked_about_again() {
    let server = Server::start(|_| grant(9, 3600)).await;
    let s = sessions(&server, FRESH);
    for _ in 0..3 {
        let (load, _) = loader(1);
        s.session(&address(), load, false).await.unwrap();
    }
    assert_eq!((server.count("POST"), server.count("GET")), (1, 0));
}

#[tokio::test]
async fn an_outage_while_checking_answers_the_held_session_and_burns_no_attempt() {
    let outage = Arc::new(AtomicUsize::new(0));
    let state = outage.clone();
    let server =
        Server::start(
            move |hit| match (hit.method.as_str(), state.load(Ordering::SeqCst)) {
                ("POST", _) => grant(9, 3600),
                (_, 0) => Reply::HangUp,
                _ => answer(503, ""),
            },
        )
        .await;
    let s = sessions(&server, Duration::ZERO);
    let (load, _) = loader(1);
    s.session(&address(), load, false).await.unwrap();
    for mode in [0, 1] {
        outage.store(mode, Ordering::SeqCst);
        let (load, _) = loader(1);
        let held = s.session(&address(), load, false).await.unwrap();
        assert_eq!(held.as_str(), hex_key(9), "mode {mode}");
    }
    assert_eq!(
        server.count("POST"),
        1,
        "the key was posted during an outage"
    );
}

#[tokio::test]
async fn a_session_about_to_expire_is_traded_again() {
    let server = Server::start(|_| grant(9, 30)).await;
    let s = sessions(&server, FRESH);
    for _ in 0..2 {
        let (load, _) = loader(1);
        s.session(&address(), load, false).await.unwrap();
    }
    assert_eq!((server.count("POST"), server.count("GET")), (2, 0));
}

#[tokio::test]
async fn a_refused_key_is_not_posted_again_until_the_person_asks_or_the_setting_changes() {
    let server = Server::start(|_| answer(401, "")).await;
    let s = sessions(&server, FRESH);
    for _ in 0..3 {
        let (load, _) = loader(1);
        let error = s.session(&address(), load, false).await.unwrap_err();
        assert_eq!(error.kind, Kind::WrongKey);
    }
    assert_eq!(server.count("POST"), 1, "a wrong key was posted in a loop");
    // The person asks again.
    let (load, _) = loader(1);
    assert!(s.session(&address(), load, true).await.is_err());
    assert_eq!(server.count("POST"), 2);
    // The setting changed.
    s.forget().await;
    let (load, asked) = loader(1);
    assert!(s.session(&address(), load, false).await.is_err());
    assert_eq!((server.count("POST"), asked.load(Ordering::SeqCst)), (3, 1));
}

#[tokio::test]
async fn too_many_attempts_wait_for_the_time_the_server_gave() {
    let server = Server::start(|_| Reply::Answer {
        status: 429,
        headers: vec![("Retry-After", "60".into())],
        body: String::new(),
    })
    .await;
    let s = sessions(&server, FRESH);
    let (load, _) = loader(1);
    assert_eq!(
        s.session(&address(), load, false)
            .await
            .unwrap_err()
            .retry_after_s,
        Some(60)
    );
    let (load, _) = loader(1);
    let error = s.session(&address(), load, false).await.unwrap_err();
    assert_eq!(error.kind, Kind::TooMany);
    assert!(error.retry_after_s.is_some_and(|s| (1..=61).contains(&s)));
    assert_eq!(server.count("POST"), 1);
}

#[tokio::test]
async fn a_key_that_cannot_be_had_is_broken_and_nothing_is_sent() {
    let server = Server::start(|_| grant(9, 3600)).await;
    let s = sessions(&server, FRESH);
    let load: KeyLoader = Box::new(|| Err("The OS keychain refused: locked.".into()));
    let error = s.session(&address(), load, false).await.unwrap_err();
    assert_eq!(
        error,
        RemoteError::broken("The OS keychain refused: locked.")
    );
    assert_eq!(server.hits().len(), 0);
}

#[test]
fn an_error_is_the_json_the_shell_reads() {
    let wrong = RemoteError::new(Kind::WrongKey, "no");
    assert_eq!(
        serde_json::to_value(&wrong).unwrap(),
        serde_json::json!({ "kind": "wrong-key", "message": "no" })
    );
    let many = RemoteError {
        retry_after_s: Some(30),
        ..RemoteError::new(Kind::TooMany, "wait")
    };
    assert_eq!(
        serde_json::to_value(&many).unwrap(),
        serde_json::json!({ "kind": "too-many", "message": "wait", "retryAfterS": 30 })
    );
    for (kind, name) in [
        (Kind::Unreachable, "unreachable"),
        (Kind::Unexpected, "unexpected"),
        (Kind::Broken, "broken"),
    ] {
        let json = serde_json::to_value(RemoteError::new(kind, "x")).unwrap();
        assert_eq!(json["kind"], name);
    }
}
