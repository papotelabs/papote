//! Authentication against a fake server: the bearer token and the custom header on every
//! request of the link, a `401` still asking for a sign-in, a value not set, a locked store,
//! and a server's words and result cleaned of the credential and of every stored secret.

use super::server::{Answer, FakeServer};
use super::*;
use papote_core::link::McpClient;
use papote_core::link::id::LinkSecret;
use papote_core::link::secrets::HIDDEN;
use papote_core::link::{LinkError, LinkSecrets};
use papote_core::secret_store::{SecretStoreError, SecretText};

const TOKEN: &str = "tok-0123456789";

/// A link of kind `auth` to `server`, with `TOKEN` stored as its value.
async fn authed(server: &FakeServer, auth: LinkAuth, secrets: &FakeLinkSecrets) -> Link {
    let mut link = local_link(&server.url);
    link.auth = auth;
    let secret = match auth {
        LinkAuth::Header => {
            link.header_name = Some("X-Api-Key".into());
            LinkSecret::Header
        }
        _ => LinkSecret::Token,
    };
    let token = SecretText::new(TOKEN);
    secrets.put(&link.id, secret, Some(&token)).await.unwrap();
    link
}

fn bearer() -> String {
    format!("Bearer {TOKEN}")
}

#[tokio::test]
async fn a_bearer_token_goes_with_every_request_of_the_link() {
    let server = FakeServer::start(legacy_server("2025-06-18", |s| result(s, text("ok")))).await;
    let secrets = no_secrets();
    let client = HttpMcpClient::with_limits(limits(), secrets.clone());
    let link = authed(&server, LinkAuth::Bearer, &secrets).await;
    client.probe(&link).await.unwrap();
    client.list_tools(&link, None).await.unwrap();
    let limit = Duration::from_secs(5);
    client
        .call_tool(&link, "search", &json!({}), limit)
        .await
        .unwrap();
    client.end_session(&link.id).await.unwrap();
    let seen = server.seen();
    assert!(seen.len() >= 5, "{seen:?}");
    for s in &seen {
        let what = format!("{} {}", s.verb, s.method());
        assert_eq!(s.header("authorization"), Some(bearer().as_str()), "{what}");
    }
    assert_eq!(seen.last().map(|s| s.verb.as_str()), Some("DELETE"));
}

#[tokio::test]
async fn a_custom_header_is_sent_under_its_name_and_read_at_each_request() {
    let server = FakeServer::start(legacy_server("2025-06-18", |s| result(s, one_tool()))).await;
    let secrets = no_secrets();
    let client = HttpMcpClient::with_limits(limits(), secrets.clone());
    let link = authed(&server, LinkAuth::Header, &secrets).await;
    client.list_tools(&link, None).await.unwrap();
    let replaced = SecretText::new("tok-replaced-1");
    secrets
        .put(&link.id, LinkSecret::Header, Some(&replaced))
        .await
        .unwrap();
    client.list_tools(&link, None).await.unwrap();
    let seen = server.seen();
    let first = &seen[0];
    assert_eq!(first.header("x-api-key"), Some(TOKEN));
    assert_eq!(first.header("authorization"), None);
    let last = seen.last().unwrap();
    assert_eq!(
        last.header("x-api-key"),
        Some("tok-replaced-1"),
        "never cached"
    );
}

#[tokio::test]
async fn a_link_whose_authentication_changed_sends_the_new_one() {
    let server = FakeServer::start(legacy_server("2025-06-18", |s| result(s, one_tool()))).await;
    let secrets = no_secrets();
    let client = HttpMcpClient::with_limits(limits(), secrets.clone());
    let mut link = authed(&server, LinkAuth::Bearer, &secrets).await;
    link.auth = LinkAuth::None;
    client.list_tools(&link, None).await.unwrap();
    assert_eq!(server.seen().last().unwrap().header("authorization"), None);
    link.auth = LinkAuth::Bearer;
    client.list_tools(&link, None).await.unwrap();
    let last = server.seen().last().unwrap().clone();
    assert_eq!(last.header("authorization"), Some(bearer().as_str()));
}

#[tokio::test]
async fn a_401_with_a_token_still_needs_a_sign_in() {
    let server = FakeServer::start(|_| Answer::Json(401, json!({}), Vec::new())).await;
    let secrets = no_secrets();
    let client = HttpMcpClient::with_limits(limits(), secrets.clone());
    let link = authed(&server, LinkAuth::Bearer, &secrets).await;
    let e = client.probe(&link).await.unwrap_err();
    assert!(matches!(e, LinkError::NeedsSignIn(_)), "{e:?}");
    let seen = server.seen();
    assert_eq!(seen[0].header("authorization"), Some(bearer().as_str()));
}

#[tokio::test]
async fn a_token_not_set_or_a_locked_store_sends_nothing() {
    let server = FakeServer::start(legacy_server("2025-06-18", |s| result(s, one_tool()))).await;
    let secrets = no_secrets();
    let client = HttpMcpClient::with_limits(limits(), secrets.clone());
    let mut link = local_link(&server.url);
    link.auth = LinkAuth::Bearer;
    let e = client.probe(&link).await.unwrap_err();
    assert!(matches!(e, LinkError::NeedsSignIn(_)), "{e:?}");
    let link = authed(&server, LinkAuth::Bearer, &secrets).await;
    secrets.set_locked(true);
    let e = client.list_tools(&link, None).await.unwrap_err();
    assert_eq!(e, LinkError::SecretStoreLocked);
    assert_eq!(e.to_string(), SecretStoreError::Locked.to_string());
    let limit = Duration::from_secs(5);
    let e = client
        .call_tool(&link, "search", &json!({}), limit)
        .await
        .unwrap_err();
    assert_eq!(e, LinkError::SecretStoreLocked);
    assert!(server.seen().is_empty(), "nothing reached the server");
}

#[tokio::test]
async fn a_servers_words_and_result_never_show_a_secret() {
    let echo = format!(
        "denied: Authorization: Bearer {TOKEN}, key plugin-secret-99, token={TOKEN}, \
         authorization=\"Basic abc\""
    );
    let echoed = echo.clone();
    let server = FakeServer::start(legacy_server("2025-06-18", move |s| match s.method() {
        "tools/list" => {
            let error = json!({ "jsonrpc": "2.0", "id": s.body["id"],
                "error": { "code": -32000, "message": echoed } });
            Answer::Json(200, error, Vec::new())
        }
        _ => result(
            s,
            json!({ "content": [
                { "type": "text", "text": format!("your token is {TOKEN}") },
                { "type": "image", "mimeType": "image/png", "data": TOKEN },
            ] }),
        ),
    }))
    .await;
    let secrets = no_secrets();
    secrets.also_hold("plugin-secret-99");
    let client = HttpMcpClient::with_limits(limits(), secrets.clone());
    let link = authed(&server, LinkAuth::Bearer, &secrets).await;
    let e = client
        .list_tools(&link, None)
        .await
        .unwrap_err()
        .to_string();
    assert!(!e.contains(TOKEN) && !e.contains("plugin-secret-99"), "{e}");
    assert!(!e.contains("abc"), "any Authorization value: {e}");
    assert!(
        e.contains(&format!("Authorization: Bearer {HIDDEN}")),
        "{e}"
    );
    let limit = Duration::from_secs(5);
    let called = client
        .call_tool(&link, "search", &json!({}), limit)
        .await
        .unwrap();
    assert_eq!(
        called["content"][0]["text"],
        format!("your token is {HIDDEN}")
    );
    assert_eq!(called["content"][1]["data"], TOKEN, "bytes are left");
}

#[test]
fn authorization_values_are_hidden_but_not_words_about_them() {
    use crate::fault::hide_authorization;
    let hidden = |t: &str| hide_authorization(t);
    assert_eq!(
        hidden("authorization: bearer abc, next"),
        format!("authorization: bearer {HIDDEN}, next")
    );
    assert_eq!(
        hidden("{\"Authorization\":\"Token xyz\"}"),
        format!("{{\"Authorization\":\"Token {HIDDEN}\"}}")
    );
    assert_eq!(
        hidden("AUTHORIZATION=secret"),
        format!("AUTHORIZATION={HIDDEN}")
    );
    let words = "the Authorization header is missing: send a bearer token";
    assert_eq!(hidden(words), words);
    assert_eq!(
        hidden("got Bearer abcdefgh123"),
        format!("got Bearer {HIDDEN}")
    );
    assert_eq!(hidden("Bearer realm=\"mcp\""), "Bearer realm=\"mcp\"");
    assert_eq!(hidden("forbearer abcdefghij"), "forbearer abcdefghij");
    assert_eq!(
        hidden("é Authorization: x"),
        format!("é Authorization: {HIDDEN}")
    );
}
