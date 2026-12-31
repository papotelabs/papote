//! An OAuth link's requests against the fake OAuth world: the access token sent, renewed a
//! minute before it expires and once after a `401` (the request then sent once more), one
//! renewal at a time, a rotated refresh token kept, a refused renewal or none possible asking
//! for a sign-in, and a `403 insufficient_scope` recording the scopes wanted.

use super::oauth_world::*;
use super::server::{Answer, FakeServer, Seen};
use super::*;

/// A token endpoint renewing `rt-1` into `at-2` and `rt-2`, refusing anything else.
fn rotating(seen: &Seen) -> Answer {
    if seen.form("grant_type").as_deref() == Some("refresh_token")
        && seen.form("refresh_token").as_deref() == Some("rt-1")
    {
        tokens("at-2", Some("rt-2"), Some(3600))
    } else {
        invalid_grant(seen)
    }
}

/// A refusal that echoes the refresh token sent, as a careless server might.
fn invalid_grant(seen: &Seen) -> Answer {
    let sent = seen.form("refresh_token").unwrap_or_default();
    let body =
        json!({ "error": "invalid_grant", "error_description": format!("{sent} was revoked") });
    Answer::Json(400, body, Vec::new())
}

fn token_requests(server: &FakeServer) -> Vec<Seen> {
    server
        .seen()
        .into_iter()
        .filter(|s| s.path == "/token")
        .collect()
}

#[tokio::test]
async fn a_link_not_signed_in_asks_for_a_sign_in() {
    let server = World::default().start().await;
    let (client, _) = oauth_client();
    let e = list(&client, &oauth_link(&server)).await.unwrap_err();
    assert_eq!(
        e,
        LinkError::NeedsSignIn("this link is not signed in yet".into())
    );
    assert!(server.seen().is_empty(), "nothing was sent");
}

#[tokio::test]
async fn a_token_about_to_expire_is_renewed_first_and_the_new_refresh_token_kept() {
    let world = World {
        mcp: Arc::new(|s| accept_token(s, "at-2")),
        token: Arc::new(rotating),
        ..World::default()
    };
    let server = world.start().await;
    let (client, secrets) = oauth_client();
    let link = oauth_link(&server);
    signed_in(&secrets, &link, &server, "at-1", Some("rt-1"), Some(30_000)).await;
    list(&client, &link).await.unwrap();
    let asked = token_requests(&server);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].form("client_id").as_deref(), Some("reg-1"));
    assert_eq!(
        asked[0].form("resource"),
        Some(crate::oauth::resource_of(&link.url))
    );
    let mcp: Vec<_> = server
        .seen()
        .into_iter()
        .filter(|s| s.path == "/mcp")
        .collect();
    assert_eq!(mcp.len(), 1, "the old token was never sent");
    assert_eq!(mcp[0].header("authorization"), Some("Bearer at-2"));
    let kept = saved(&secrets, &link).await;
    assert_eq!(kept.access_token.expose(), "at-2");
    assert_eq!(kept.refresh_token.unwrap().expose(), "rt-2");
}

#[tokio::test]
async fn a_401_renews_once_and_sends_the_request_once_more() {
    let world = World {
        mcp: Arc::new(|s| accept_token(s, "at-2")),
        token: Arc::new(rotating),
        ..World::default()
    };
    let server = world.start().await;
    let (client, secrets) = oauth_client();
    let link = oauth_link(&server);
    signed_in(&secrets, &link, &server, "at-1", Some("rt-1"), None).await;
    list(&client, &link).await.unwrap();
    let sent: Vec<Option<String>> = server
        .seen()
        .into_iter()
        .filter(|s| s.path == "/mcp")
        .map(|s| s.header("authorization").map(str::to_owned))
        .collect();
    assert_eq!(
        sent,
        [Some("Bearer at-1".into()), Some("Bearer at-2".into())]
    );
    assert_eq!(token_requests(&server).len(), 1);
}

#[tokio::test]
async fn a_refused_renewal_asks_for_a_sign_in_and_shows_no_token() {
    let world = World {
        mcp: Arc::new(|s| accept_token(s, "never")),
        token: Arc::new(invalid_grant),
        ..World::default()
    };
    let server = world.start().await;
    let (client, secrets) = oauth_client();
    let link = oauth_link(&server);
    signed_in(&secrets, &link, &server, "at-1", Some("rt-revoked-1"), None).await;
    let e = list(&client, &link).await.unwrap_err();
    let LinkError::NeedsSignIn(words) = &e else {
        panic!("a sign-in was expected: {e:?}");
    };
    assert!(words.contains("invalid_grant"), "{words}");
    assert!(!words.contains("rt-revoked-1"), "{words}");
    let mcp = server
        .seen()
        .into_iter()
        .filter(|s| s.path == "/mcp")
        .count();
    assert_eq!(mcp, 1, "the request is not sent again without a new token");

    // No refresh token: the 401 asks for a sign-in straight away.
    let (client, secrets) = oauth_client();
    signed_in(&secrets, &link, &server, "at-1", None, None).await;
    let before = token_requests(&server).len();
    let e = list(&client, &link).await.unwrap_err();
    assert!(matches!(e, LinkError::NeedsSignIn(_)), "{e:?}");
    assert_eq!(token_requests(&server).len(), before);
}

#[tokio::test]
async fn one_renewal_at_a_time_serves_every_waiting_request() {
    // Each of the four requests reads the expired tokens before it waits for the link's turn,
    // and the one whose turn it is reads them once more before it asks: the token endpoint
    // answers only after those five reads, so every request is known to wait on that renewal.
    let store = StaleReads::new("at-1");
    let all_waiting = store.clone();
    let world = World {
        mcp: Arc::new(|s| accept_token(s, "at-2")),
        token: Arc::new(move |s| {
            Answer::When(Box::pin(all_waiting.reached(5)), Box::new(rotating(s)))
        }),
        ..World::default()
    };
    let server = world.start().await;
    // A request waiting on another's renewal spends its own exchange limit (the whole call's
    // deadline): a production-sized one, so a loaded machine is no race.
    let limits = Limits {
        exchange: Duration::from_secs(10),
        ..limits()
    };
    let client = HttpMcpClient::for_oauth_tests(limits, store.clone());
    let link = oauth_link(&server);
    signed_in(
        &store.inner,
        &link,
        &server,
        "at-1",
        Some("rt-1"),
        Some(-1_000),
    )
    .await;
    let (a, b, c, d) = tokio::join!(
        list(&client, &link),
        list(&client, &link),
        list(&client, &link),
        list(&client, &link)
    );
    for listed in [a, b, c, d] {
        listed.unwrap();
    }
    assert_eq!(token_requests(&server).len(), 1);
}

#[tokio::test]
async fn a_403_for_scope_asks_for_a_sign_in_with_the_scopes_named() {
    let world = World {
        mcp: Arc::new(|_| {
            let challenge = r#"Bearer error="insufficient_scope", scope="write""#;
            Answer::Json(403, json!({}), vec![("www-authenticate", challenge.into())])
        }),
        ..World::default()
    };
    let server = world.start().await;
    let (client, secrets) = oauth_client();
    let link = oauth_link(&server);
    signed_in(&secrets, &link, &server, "at-1", Some("rt-1"), None).await;
    let e = list(&client, &link).await.unwrap_err();
    assert_eq!(
        e,
        LinkError::NeedsSignIn(
            "the server needs a sign-in with more access (403): it asks for write".into()
        )
    );
    assert_eq!(saved(&secrets, &link).await.scopes_wanted, ["write"]);
    assert!(token_requests(&server).is_empty(), "no renewal for a 403");
}

#[tokio::test]
async fn a_server_echoing_the_token_has_it_hidden() {
    let world = World {
        mcp: Arc::new(|s| {
            let said = format!(
                "bad token {}",
                s.header("authorization")
                    .unwrap_or_default()
                    .trim_start_matches("Bearer ")
            );
            Answer::Raw(400, "text/plain", said.into_bytes(), Vec::new())
        }),
        ..World::default()
    };
    let server = world.start().await;
    let (client, secrets) = oauth_client();
    let link = oauth_link(&server);
    signed_in(&secrets, &link, &server, "zz-access-token-1", None, None).await;
    let e = list(&client, &link).await.unwrap_err().to_string();
    assert!(!e.contains("zz-access-token-1"), "{e}");
}
