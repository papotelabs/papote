//! The adapter against a fake provider on `127.0.0.1`: a Google and a Meta sign-in end to end,
//! a renewal, a narrowing to a grant's scopes, a revoke, and the errors' words.

mod provider;

use crate::ProviderOAuth;
use papote_core::accounts::{
    AccountError, AccountOAuth, ClientCredentials, ConnectPlan, ConnectSession, provider as entry,
};
use papote_core::oauth::{ClientAuth, ClientRef, OAuthTokens};
use papote_core::secret_store::SecretText;
use papote_core::time::Timestamp;
use papote_oauth::CALLBACK_MISMATCH;
use provider::{FakeProvider, Seen};
use serde_json::{Value, json};

const READ: &str = "https://www.googleapis.com/auth/gmail.readonly";
const NOW: Timestamp = Timestamp(1_000_000);

fn plan(provider: &str, secret: Option<&str>) -> ConnectPlan {
    let entry = entry(provider).unwrap();
    ConnectPlan {
        provider: entry,
        client: ClientCredentials {
            id: "client-1".into(),
            secret: secret.map(SecretText::new),
            which: ClientRef::Own,
        },
        redirect_uri: "http://127.0.0.1:5123/callback".into(),
        scopes: vec!["openid".into(), "email".into(), READ.into()],
        extra: vec![
            ("access_type".into(), "offline".into()),
            ("login_hint".into(), "me@gmail.com".into()),
        ],
    }
}

fn query_of(address: &str) -> Vec<(String, String)> {
    url::Url::parse(address)
        .unwrap()
        .query_pairs()
        .into_owned()
        .collect()
}

fn param(address: &str, name: &str) -> Option<String> {
    query_of(address)
        .into_iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v)
}

fn callback(session: &dyn ConnectSession, extra: &str) -> String {
    let state = param(session.address(), "state").unwrap();
    format!("code=c-1&state={state}{extra}")
}

fn google_answer(seen: &Seen) -> (u16, Value) {
    match (seen.verb.as_str(), seen.path.as_str()) {
        ("POST", "/token") if seen.form("grant_type").as_deref() == Some("authorization_code") => (
            200,
            json!({ "access_token": "at-google-1", "token_type": "Bearer", "expires_in": 3600,
                    "refresh_token": "rt-google-1",
                    "scope": format!("openid https://www.googleapis.com/auth/userinfo.email {READ}") }),
        ),
        ("POST", "/token") => match seen.form("refresh_token").as_deref() {
            Some("rt-spent-1") => (
                400,
                json!({ "error": "invalid_grant",
                                                  "error_description": "Token rt-spent-1 has been expired or revoked." }),
            ),
            Some("rt-busy-1") => (503, json!({ "error": "temporarily_unavailable" })),
            _ => (
                200,
                json!({ "access_token": "at-google-2", "token_type": "Bearer",
                               "expires_in": 3600, "refresh_token": "rt-google-2" }),
            ),
        },
        ("GET", "/v1/userinfo") if seen.header("authorization") == Some("Bearer at-google-1") => (
            200,
            json!({ "sub": "1234", "email": "Me@Gmail.com", "email_verified": true, "name": "Me" }),
        ),
        ("GET", "/v1/userinfo") => (401, json!({ "error": "invalid_token" })),
        ("POST", "/revoke") => match seen.form("token").as_deref() {
            Some("rt-google-1") => (200, json!({})),
            Some("rt-gone-1") => (400, json!({ "error": "invalid_token" })),
            _ => (
                400,
                json!({ "error": "invalid_request", "error_description": "bad rt-other-1" }),
            ),
        },
        _ => (404, json!({})),
    }
}

#[tokio::test]
async fn a_google_sign_in_is_checked_exchanged_and_identified() {
    let server = FakeProvider::start(google_answer).await;
    let oauth = ProviderOAuth::for_tests(&server.base);
    let session = oauth.begin(plan("google", Some("cs-123456"))).unwrap();
    let address = session.address().to_owned();
    assert!(address.starts_with(&format!("{}/o/oauth2/v2/auth?", server.base)));
    for (name, value) in [
        ("client_id", "client-1"),
        ("redirect_uri", "http://127.0.0.1:5123/callback"),
        ("code_challenge_method", "S256"),
        ("access_type", "offline"),
        ("login_hint", "me@gmail.com"),
    ] {
        assert_eq!(param(&address, name).as_deref(), Some(value), "{name}");
    }
    assert_eq!(
        param(&address, "scope").unwrap(),
        format!("openid email {READ}")
    );
    assert_eq!(
        param(&address, "resource"),
        None,
        "a provider takes no resource"
    );
    assert!(!address.contains("cs-123456"), "never the client secret");

    let wrong = session
        .finish("code=c-1&state=forged", NOW)
        .await
        .unwrap_err();
    assert_eq!(wrong, AccountError::Failed(CALLBACK_MISMATCH.into()));
    assert!(
        server.seen().is_empty(),
        "nothing is asked for a callback not ours"
    );

    // Google puts `iss` in its callback; the catalogue checks no issuer, so it is ignored.
    let query = callback(session.as_ref(), "&iss=https%3A%2F%2Faccounts.google.com");
    let connected = session.finish(&query, NOW).await.unwrap();
    let seen = server.seen();
    let token = &seen[0];
    assert_eq!(token.form("code").as_deref(), Some("c-1"));
    assert_eq!(token.form("client_secret").as_deref(), Some("cs-123456"));
    assert!(token.form("code_verifier").is_some());
    assert_eq!(token.form("resource"), None);
    assert_eq!(seen[1].path, "/v1/userinfo");
    let t = &connected.tokens;
    assert_eq!(t.access_token.expose(), "at-google-1");
    assert_eq!(t.refresh_token.as_ref().unwrap().expose(), "rt-google-1");
    assert_eq!(t.expires_at, Some(Timestamp(NOW.0 + 3_600_000)));
    assert!(t.scopes.contains(&READ.to_owned()));
    assert_eq!(
        (t.client_auth, t.resource.as_deref()),
        (ClientAuth::SecretPost, None)
    );
    assert_eq!(connected.identity.subject, "1234");
    assert_eq!(connected.identity.email.as_deref(), Some("Me@Gmail.com"));
    assert!(connected.identity.email_verified);
    assert!(
        !format!("{connected:?}").contains("at-google-1"),
        "Debug hides tokens"
    );
}

fn saved(server: &FakeProvider, refresh: &str) -> OAuthTokens {
    OAuthTokens {
        access_token: SecretText::new("at-google-1"),
        refresh_token: Some(SecretText::new(refresh)),
        expires_at: Some(NOW),
        scopes: vec![READ.into()],
        scopes_wanted: Vec::new(),
        issuer: String::new(),
        token_endpoint: format!("{}/token", server.base),
        client_id: "client-1".into(),
        resource: None,
        subject: Some("1234".into()),
        client: Some(ClientRef::Own),
        client_auth: ClientAuth::SecretPost,
    }
}

#[tokio::test]
async fn a_renewal_keeps_a_rotated_token_and_tells_a_refusal_from_an_outage() {
    let server = FakeProvider::start(google_answer).await;
    let oauth = ProviderOAuth::for_tests(&server.base);
    let google = entry("google").unwrap();
    let secret = SecretText::new("cs-123456");
    let renewed = oauth
        .refresh(google, &saved(&server, "rt-google-1"), Some(&secret), NOW)
        .await
        .unwrap();
    assert_eq!(renewed.access_token.expose(), "at-google-2");
    assert_eq!(renewed.refresh_token.unwrap().expose(), "rt-google-2");
    assert_eq!(renewed.subject.as_deref(), Some("1234"), "the rest is kept");
    assert_eq!(
        server.seen()[0].form("client_secret").as_deref(),
        Some("cs-123456")
    );

    let spent = oauth
        .refresh(google, &saved(&server, "rt-spent-1"), Some(&secret), NOW)
        .await
        .unwrap_err();
    assert!(matches!(spent, AccountError::NeedsSignIn(_)), "{spent}");
    assert!(!spent.to_string().contains("rt-spent-1"), "{spent}");
    let busy = oauth
        .refresh(google, &saved(&server, "rt-busy-1"), Some(&secret), NOW)
        .await
        .unwrap_err();
    assert!(matches!(busy, AccountError::Unavailable(_)), "{busy}");
    let no_secret = oauth
        .refresh(google, &saved(&server, "rt-google-1"), None, NOW)
        .await
        .unwrap_err();
    assert!(
        matches!(no_secret, AccountError::NeedsSignIn(_)),
        "no client secret needs a new sign-in"
    );
}

#[tokio::test]
async fn a_narrowing_asks_only_the_grants_scopes() {
    let server = FakeProvider::start(google_answer).await;
    let oauth = ProviderOAuth::for_tests(&server.base);
    let google = entry("google").unwrap();
    let secret = SecretText::new("cs-123456");
    let asked = vec!["email".to_owned(), "openid".to_owned()];
    let narrowed = oauth
        .narrow(
            google,
            &saved(&server, "rt-google-1"),
            Some(&secret),
            &asked,
            NOW,
        )
        .await
        .unwrap();
    let seen = server.seen();
    assert_eq!(seen[0].form("grant_type").as_deref(), Some("refresh_token"));
    assert_eq!(seen[0].form("scope").as_deref(), Some("email openid"));
    assert_eq!(narrowed.access_token.expose(), "at-google-2");
    assert_eq!(
        narrowed.scopes, asked,
        "a reply naming no scope is for those asked, never the account's"
    );
    // A plain renewal asks no scope: the grant's own.
    oauth
        .refresh(google, &saved(&server, "rt-google-1"), Some(&secret), NOW)
        .await
        .unwrap();
    assert_eq!(server.seen()[1].form("scope"), None);
}

#[tokio::test]
async fn a_revoke_withdraws_the_refresh_token_and_its_words_hide_it() {
    let server = FakeProvider::start(google_answer).await;
    let oauth = ProviderOAuth::for_tests(&server.base);
    let google = entry("google").unwrap();
    oauth
        .revoke(google, &saved(&server, "rt-google-1"))
        .await
        .unwrap();
    assert_eq!(
        server.seen()[0].form("token").as_deref(),
        Some("rt-google-1")
    );
    oauth
        .revoke(google, &saved(&server, "rt-gone-1"))
        .await
        .unwrap();
    let e = oauth
        .revoke(google, &saved(&server, "rt-other-1"))
        .await
        .unwrap_err();
    assert!(e.to_string().contains("Google refused the revoke"), "{e}");
    assert!(!e.to_string().contains("rt-other-1"), "{e}");
    let ms = entry("microsoft").unwrap();
    assert!(
        oauth
            .revoke(ms, &saved(&server, "rt-google-1"))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn an_identity_endpoint_that_refuses_fails_the_sign_in() {
    let server = FakeProvider::start(|seen| match seen.path.as_str() {
        "/token" => (
            200,
            json!({ "access_token": "at-other-1", "token_type": "Bearer", "expires_in": 3600 }),
        ),
        _ => (401, json!({})),
    })
    .await;
    let oauth = ProviderOAuth::for_tests(&server.base);
    let session = oauth.begin(plan("google", Some("cs-123456"))).unwrap();
    let e = session
        .finish(&callback(session.as_ref(), ""), NOW)
        .await
        .unwrap_err();
    assert!(e.to_string().contains("did not say who signed in"), "{e}");
    assert!(!e.to_string().contains("at-other-1"));
}

#[tokio::test]
async fn a_meta_token_is_swapped_for_a_long_lived_one() {
    let server = FakeProvider::start(|seen| match (seen.verb.as_str(), seen.path.as_str()) {
        ("POST", "/v23.0/oauth/access_token") => match seen.form("grant_type").as_deref() {
            Some("authorization_code") => (
                200,
                json!({ "access_token": "at-short-1", "token_type": "bearer",
                                "expires_in": 3600 }),
            ),
            Some("fb_exchange_token")
                if seen.form("fb_exchange_token").as_deref() == Some("at-short-1") =>
            {
                (
                    200,
                    json!({ "access_token": "at-long-1", "token_type": "bearer",
                                    "expires_in": 5_184_000 }),
                )
            }
            _ => (400, json!({ "error": "invalid_request" })),
        },
        ("GET", "/v23.0/me?fields=id,name,email") => (
            200,
            json!({ "id": "42", "name": "Me", "email": "me@example.com" }),
        ),
        ("DELETE", "/v23.0/me/permissions") => (200, json!({ "success": true })),
        _ => (404, json!({})),
    })
    .await;
    let oauth = ProviderOAuth::for_tests(&server.base);
    let session = oauth.begin(plan("meta", Some("app-secret-1"))).unwrap();
    assert!(session.address().contains("/v23.0/dialog/oauth?"));
    let connected = session
        .finish(&callback(session.as_ref(), ""), NOW)
        .await
        .unwrap();
    let t = &connected.tokens;
    assert_eq!(t.access_token.expose(), "at-long-1");
    assert_eq!(t.refresh_token, None);
    assert_eq!(t.expires_at, Some(Timestamp(NOW.0 + 5_184_000_000)));
    let seen = server.seen();
    assert_eq!(
        seen[1].form("client_secret").as_deref(),
        Some("app-secret-1")
    );
    assert_eq!(seen[2].header("authorization"), Some("Bearer at-long-1"));
    assert_eq!(connected.identity.subject, "42");
    assert!(connected.identity.email_verified);

    let meta = entry("meta").unwrap();
    oauth.revoke(meta, t).await.unwrap();
    let delete = &server.seen()[3];
    assert_eq!(delete.verb, "DELETE");
    assert_eq!(delete.header("authorization"), Some("Bearer at-long-1"));
}

#[test]
fn the_strict_way_takes_the_catalogues_https_addresses() {
    let oauth = ProviderOAuth::new();
    for p in papote_core::accounts::providers() {
        let url = oauth.address(p.token).unwrap();
        assert_eq!(url.scheme(), "https");
    }
    let session = oauth.begin(plan("microsoft", None)).unwrap();
    assert!(
        session
            .address()
            .starts_with("https://login.microsoftonline.com/common/oauth2/v2.0/authorize?")
    );
}
