//! A sign-in against the fake OAuth world: the challenge of a `401`, discovery and its
//! fallbacks, the refusal of an address the flow may not reach, registration against a typed
//! client id and none, the authorize address, the callback and the token exchange.

use super::oauth_world::*;
use super::server::FakeServer;
use super::*;
use crate::oauth::pkce::code_challenge;
use crate::oauth::{ChallengeOutcome, NEEDS_CLIENT_ID, SignInChallenge};

const REDIRECT: &str = "http://127.0.0.1:5999/callback";

fn param(url: &url::Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.into_owned())
}

#[tokio::test]
async fn the_challenge_of_a_401_is_read_and_a_server_without_one_needs_none() {
    let server = World::default().start().await;
    let (client, _) = oauth_client();
    let challenge = challenge_of(&client, &oauth_link(&server)).await;
    assert_eq!(challenge.scope.as_deref(), Some("read"));
    let expected = format!(
        "http://127.0.0.1:{}/.well-known/oauth-protected-resource/mcp",
        server.port
    );
    assert_eq!(challenge.resource_metadata.unwrap().as_str(), expected);
    assert!(
        server
            .seen()
            .iter()
            .all(|s| s.header("authorization").is_none())
    );

    let open = FakeServer::start(legacy_server("2025-06-18", |s| result(s, one_tool()))).await;
    let outcome = client.fetch_challenge(&oauth_link(&open)).await.unwrap();
    assert_eq!(outcome, ChallengeOutcome::NotNeeded);
    assert!(
        open.wait_for(|s| s.verb == "DELETE").await.is_some(),
        "the probe's session is ended"
    );
}

#[tokio::test]
async fn a_whole_sign_in_registers_exchanges_the_code_and_keeps_the_tokens() {
    let server = World::default().start().await;
    let (client, secrets) = oauth_client();
    let link = oauth_link(&server);
    let challenge = challenge_of(&client, &link).await;
    let request = client
        .begin_sign_in(&link, &challenge, REDIRECT)
        .await
        .unwrap();
    let base = format!("http://127.0.0.1:{}", server.port);
    assert_eq!(request.issuer, base);
    assert_eq!(request.client_id, "reg-1");
    assert_eq!(request.scopes, ["read"], "the challenge's scope");
    let url = &request.url;
    assert_eq!(url.path(), "/authorize");
    assert_eq!(param(url, "client_id").as_deref(), Some("reg-1"));
    assert_eq!(param(url, "redirect_uri").as_deref(), Some(REDIRECT));
    assert_eq!(param(url, "resource"), Some(format!("{base}/mcp")));
    assert_eq!(param(url, "code_challenge_method").as_deref(), Some("S256"));
    assert_eq!(
        param(url, "code_challenge"),
        Some(code_challenge(request.verifier.expose()))
    );
    let registered = server
        .seen()
        .into_iter()
        .find(|s| s.path == "/register")
        .unwrap();
    assert_eq!(registered.body["redirect_uris"], json!([REDIRECT]));
    assert_eq!(registered.body["token_endpoint_auth_method"], "none");
    assert_eq!(registered.body["client_name"], "Papote");

    let query = format!("code=c-1&state={}&iss={}", request.state, base);
    client
        .finish_sign_in(&link, &request, &query)
        .await
        .unwrap();
    let token = server
        .seen()
        .into_iter()
        .find(|s| s.path == "/token")
        .unwrap();
    assert_eq!(
        token.form("grant_type").as_deref(),
        Some("authorization_code")
    );
    assert_eq!(token.form("code").as_deref(), Some("c-1"));
    assert_eq!(token.form("redirect_uri").as_deref(), Some(REDIRECT));
    assert_eq!(token.form("client_id").as_deref(), Some("reg-1"));
    assert_eq!(
        token.form("code_verifier").as_deref(),
        Some(request.verifier.expose())
    );
    assert_eq!(token.form("resource"), Some(format!("{base}/mcp")));
    let kept = saved(&secrets, &link).await;
    assert_eq!(kept.access_token.expose(), "at-1");
    assert_eq!(kept.refresh_token.unwrap().expose(), "rt-1");
    assert_eq!(
        (kept.client_id.as_str(), kept.issuer.as_str()),
        ("reg-1", base.as_str())
    );
    assert!(kept.expires_at.is_some());

    list(&client, &link).await.unwrap();
    let last = server.seen().pop().unwrap();
    assert_eq!(last.header("authorization"), Some("Bearer at-1"));
}

#[tokio::test]
async fn a_bad_callback_exchanges_nothing() {
    let server = World::default().start().await;
    let (client, secrets) = oauth_client();
    let link = oauth_link(&server);
    let challenge = challenge_of(&client, &link).await;
    let request = client
        .begin_sign_in(&link, &challenge, REDIRECT)
        .await
        .unwrap();
    let wrong = format!("code=c-1&state={}&iss=https://evil.example", request.state);
    let e = client
        .finish_sign_in(&link, &request, &wrong)
        .await
        .unwrap_err();
    assert!(!e.to_string().contains("evil"), "{e}");
    let denied = format!("error=access_denied&state={}", request.state);
    let e = client
        .finish_sign_in(&link, &request, &denied)
        .await
        .unwrap_err();
    assert_eq!(e.to_string(), "the sign-in was cancelled in the browser");
    assert!(server.seen().iter().all(|s| s.path != "/token"));
    assert_eq!(read_tokens_of(&secrets, &link).await, None);
}

async fn read_tokens_of(
    secrets: &FakeLinkSecrets,
    link: &Link,
) -> Option<papote_core::link::OAuthTokens> {
    papote_core::link::oauth::read_tokens(secrets, &link.id)
        .await
        .unwrap()
}

#[tokio::test]
async fn discovery_falls_back_to_the_root_and_to_openid() {
    let world = World {
        resource_at_root_only: true,
        openid_only: true,
        challenge: "Bearer".into(),
        ..World::default()
    };
    let server = world.start().await;
    let (client, _) = oauth_client();
    let link = oauth_link(&server);
    let challenge = challenge_of(&client, &link).await;
    assert_eq!(challenge, Default::default());
    let request = client
        .begin_sign_in(&link, &challenge, REDIRECT)
        .await
        .unwrap();
    assert_eq!(
        request.scopes,
        ["read", "write"],
        "the resource's scopes_supported"
    );
    let paths: Vec<String> = server
        .seen()
        .into_iter()
        .filter(|s| s.verb == "GET")
        .map(|s| s.path)
        .collect();
    assert_eq!(
        paths,
        [
            "/.well-known/oauth-protected-resource/mcp",
            "/.well-known/oauth-protected-resource",
            "/.well-known/oauth-authorization-server",
            "/.well-known/openid-configuration",
        ]
    );
}

#[tokio::test]
async fn an_address_the_flow_may_not_reach_is_refused() {
    let server = World::default().start().await;
    let link = oauth_link(&server);
    // The strict client: the metadata on http://127.0.0.1 is refused before any request.
    let strict = HttpMcpClient::with_limits(limits(), no_secrets());
    let challenge = challenge_of(&strict, &link).await;
    let e = strict
        .begin_sign_in(&link, &challenge, REDIRECT)
        .await
        .unwrap_err();
    assert!(e.to_string().contains("not an https address"), "{e}");
    assert!(server.seen().iter().all(|s| s.verb != "GET"));
    // A name resolving to loopback is refused by the dial, with no offer to confirm it.
    let named = SignInChallenge {
        resource_metadata: Some(
            format!(
                "https://localhost:{}/.well-known/oauth-protected-resource",
                server.port
            )
            .parse()
            .unwrap(),
        ),
        ..Default::default()
    };
    let e = strict
        .begin_sign_in(&link, &named, REDIRECT)
        .await
        .unwrap_err();
    assert!(matches!(e, LinkError::Failed(_)), "{e:?}");
    assert!(
        e.to_string().contains("only reaches public addresses"),
        "{e}"
    );

    // A metadata document naming a private address.
    let private = World {
        authorization_server: Some("https://10.0.0.5/".into()),
        ..World::default()
    }
    .start()
    .await;
    let (client, _) = oauth_client();
    let link = oauth_link(&private);
    let challenge = challenge_of(&client, &link).await;
    let e = client
        .begin_sign_in(&link, &challenge, REDIRECT)
        .await
        .unwrap_err();
    assert!(
        e.to_string().contains("on this computer or your network"),
        "{e}"
    );
}

#[tokio::test]
async fn a_typed_client_id_is_used_and_none_at_all_stops_the_sign_in() {
    let server = World {
        registration: false,
        ..World::default()
    }
    .start()
    .await;
    let (client, _) = oauth_client();
    let mut link = oauth_link(&server);
    let challenge = challenge_of(&client, &link).await;
    let e = client
        .begin_sign_in(&link, &challenge, REDIRECT)
        .await
        .unwrap_err();
    assert_eq!(e, LinkError::Failed(NEEDS_CLIENT_ID.into()));
    link.client_id = Some("typed-1".into());
    let request = client
        .begin_sign_in(&link, &challenge, REDIRECT)
        .await
        .unwrap();
    assert_eq!(param(&request.url, "client_id").as_deref(), Some("typed-1"));
    assert!(server.seen().iter().all(|s| s.path != "/register"));
}

#[tokio::test]
async fn a_sign_in_again_asks_for_the_scopes_wanted_since() {
    let server = World::default().start().await;
    let (client, secrets) = oauth_client();
    let link = oauth_link(&server);
    signed_in(&secrets, &link, &server, "at-1", None, None).await;
    let mut kept = saved(&secrets, &link).await;
    kept.want_scopes(["write"]);
    papote_core::link::oauth::save_tokens(secrets.as_ref(), &link.id, &kept)
        .await
        .unwrap();
    let challenge = SignInChallenge {
        scope: Some("admin".into()),
        ..Default::default()
    };
    let request = client
        .begin_sign_in(&link, &challenge, REDIRECT)
        .await
        .unwrap();
    assert_eq!(request.scopes, ["admin", "read", "write"]);
}
