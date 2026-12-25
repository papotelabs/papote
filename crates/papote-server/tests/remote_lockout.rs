//! The remote backend cannot be used to lock the person out: requests without a well-formed
//! bearer count for nothing, a right credential passes while its address is blocked, and a wrong
//! one keeps counting. And the headers and files of the HTTP front that go with it.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::remote_harness::{KEY, Opts, Rig};
use papote_server::rate_limit::IP_FAILURES;

fn wrong_bearer() -> String {
    format!("Bearer {}", "1".repeat(64))
}

/// A GET or DELETE of the session endpoint from the page's origin, `authorization` as given.
async fn session_request(rig: &Rig, method: &str, authorization: Option<&str>) -> u16 {
    let auth = authorization
        .map(|a| format!("Authorization: {a}\r\n"))
        .unwrap_or_default();
    let extra = format!("Origin: {}\r\n{auth}", rig.origin());
    rig.request(method, "/papote/session", &extra).await.status
}

#[tokio::test]
async fn requests_without_a_well_formed_bearer_count_for_nothing() {
    // One address for all of them (the peer's): an <img> on any website sends these.
    let rig = Rig::start(Opts::untrusted()).await;
    let upper = format!("Bearer {}", "A".repeat(64));
    let shapes: [Option<&str>; 8] = [
        None,
        Some("Bearer nope"),
        Some("Bearer "),
        Some("Basic abc"),
        Some(&upper),
        Some("Bearer 11"),
        Some("bearer 1111111111111111111111111111111111111111111111111111111111111111"),
        Some(KEY),
    ];
    for _ in 0..IP_FAILURES {
        for method in ["GET", "DELETE"] {
            for shape in shapes {
                assert_eq!(session_request(&rig, method, shape).await, 401, "{shape:?}");
            }
        }
    }
    // The address is not blocked: a wrong key is an ordinary 401, and the right one signs in.
    assert_eq!(rig.sign_in(&"1".repeat(64)).await.status, 401);
    assert_eq!(rig.sign_in(KEY).await.status, 200);
}

#[tokio::test]
async fn a_wrong_well_formed_bearer_counts_and_a_live_session_still_checks_and_signs_out() {
    let rig = Rig::start(Opts::untrusted()).await;
    let session = rig.session().await;
    let wrong = wrong_bearer();
    // A wrong session that is checked counts; one that is signed out does not (the shell signs
    // out with whatever it kept, and it may be gone): the DELETEs here take nothing off the
    // five that block the address.
    for _ in 0..IP_FAILURES {
        assert_eq!(session_request(&rig, "DELETE", Some(&wrong)).await, 401);
        assert_eq!(session_request(&rig, "GET", Some(&wrong)).await, 401);
    }
    // Blocked: a wrong one waits, the right session is still answered, on GET and on DELETE.
    assert_eq!(session_request(&rig, "GET", Some(&wrong)).await, 429);
    assert_eq!(session_request(&rig, "DELETE", Some(&wrong)).await, 429);
    let right = format!("Bearer {session}");
    assert_eq!(session_request(&rig, "GET", Some(&right)).await, 200);
    assert_eq!(session_request(&rig, "DELETE", Some(&right)).await, 204);
}

#[tokio::test]
async fn the_right_key_and_a_live_session_pass_while_blocked_and_a_wrong_one_keeps_counting() {
    let rig = Rig::start(Opts::untrusted()).await;
    let session = rig.session().await;
    let wrong = "1".repeat(64);
    for _ in 0..IP_FAILURES {
        assert_eq!(rig.sign_in(&wrong).await.status, 401);
    }
    let blocked = rig.sign_in(&wrong).await;
    assert_eq!(blocked.status, 429, "{}", blocked.head);
    let first: u64 = blocked.header("Retry-After").unwrap().parse().unwrap();
    // The key signs in, opens the socket; so does the session: all while blocked.
    assert_eq!(rig.sign_in(KEY).await.status, 200);
    assert_eq!(rig.ws_status_signed_in().await, 101);
    assert_eq!(rig.ws_status(&session).await, 101);
    // A wrong one is counted even now: five more start a longer block.
    for _ in 0..IP_FAILURES {
        assert_eq!(rig.sign_in(&wrong).await.status, 429);
    }
    let after = rig.sign_in(&wrong).await;
    let later: u64 = after.header("Retry-After").unwrap().parse().unwrap();
    assert!(
        later > first,
        "the block did not grow: {first} then {later}"
    );
    assert_eq!(rig.ws_status(&wrong).await, 429);
    assert_eq!(
        rig.ws_status_signed_in().await,
        101,
        "still never locked out"
    );
    // The key is no socket credential in a remote backend: it waits like any wrong one.
    assert_eq!(rig.ws_status(KEY).await, 429);
}

#[tokio::test]
async fn the_headers_pin_the_host_only_and_allow_no_frames() {
    let rig = Rig::start(Opts::tls()).await;
    let r = rig.get("/").await;
    assert_eq!(r.status, 200, "{}", r.head);
    assert_eq!(
        r.header("Strict-Transport-Security").as_deref(),
        Some("max-age=31536000"),
        "no includeSubDomains"
    );
    let csp = r.header("Content-Security-Policy").unwrap();
    assert!(csp.contains("frame-src 'none'"), "{csp}");
    assert!(!csp.contains("frame-src http"), "{csp}");
    assert!(csp.contains("frame-ancestors 'none'"), "{csp}");
    // Nothing is fetched from another site, and no script runs from a `blob:` in a tab.
    assert!(csp.contains("media-src 'self' data:"), "{csp}");
    assert!(csp.contains("img-src 'self' data: blob:;"), "{csp}");
    assert!(!csp.contains("https:"), "{csp}");
    assert!(csp.contains("script-src 'self';"), "{csp}");
    assert!(csp.contains("worker-src 'self' blob:"), "{csp}");
}

#[tokio::test]
async fn a_big_file_is_served_whole_by_streaming() {
    let rig = Rig::start(Opts::default()).await;
    // Several megabytes, not a multiple of any buffer size.
    let content: Vec<u8> = (0..3 * 1024 * 1024 + 17u32)
        .map(|i| (i % 251) as u8)
        .collect();
    std::fs::write(rig.shell_path().join("big.bin"), &content).unwrap();
    let r = rig.get("/big.bin").await;
    assert_eq!(r.status, 200, "{}", r.head);
    assert_eq!(
        r.header("Content-Length").unwrap(),
        content.len().to_string()
    );
    assert!(r.body == content, "the body is not the file, byte for byte");
    // HEAD says the length and sends nothing.
    let h = rig.request("HEAD", "/big.bin", "").await;
    assert_eq!(h.status, 200);
    assert_eq!(
        h.header("Content-Length").unwrap(),
        content.len().to_string()
    );
    assert!(h.body.is_empty());
}
