//! The token endpoint (wiki: External MCP servers › OAuth 2.1, Request, Refresh): the code
//! exchanged for tokens (with the PKCE verifier and the `resource`), and a refresh. Its words
//! never hold the code, the verifier or a token: the server's error is quoted only after they
//! are hidden from it.

use crate::OAuthError;
use crate::authorize::AuthorizeRequest;
use crate::net::{OAuthNet, oauth_error};
use papote_core::link::check::check_header_value;
use papote_core::link::secrets::hide_secrets;
use papote_core::oauth::{ClientAuth, OAuthTokens};
use papote_core::secret_store::SecretText;
use papote_core::time::Timestamp;
use serde_json::Value;
use url::Url;

/// Longest `expires_in` believed: a year. A larger one (or a negative) is read as unknown, so
/// the server's `401` says when the token lapsed.
const MAX_EXPIRES_IN: u64 = 365 * 24 * 3600;

/// Exchanges `code` from the callback of `request` for tokens, at `now`, as a public client.
pub async fn exchange(
    net: &OAuthNet,
    request: &AuthorizeRequest,
    code: &SecretText,
    now: Timestamp,
) -> Result<OAuthTokens, OAuthError> {
    exchange_with(net, request, code, None, now).await
}

/// [`exchange`], sending `client_secret` in the form when there is one (`client_secret_post`).
/// The blob records that it was sent ([`ClientAuth::SecretPost`]), never the secret.
pub async fn exchange_with(
    net: &OAuthNet,
    request: &AuthorizeRequest,
    code: &SecretText,
    client_secret: Option<&SecretText>,
    now: Timestamp,
) -> Result<OAuthTokens, OAuthError> {
    let mut form = vec![
        ("grant_type", "authorization_code"),
        ("code", code.expose()),
        ("redirect_uri", request.redirect_uri.as_str()),
        ("client_id", request.client_id.as_str()),
        ("code_verifier", request.verifier.expose()),
    ];
    if let Some(resource) = &request.resource {
        form.push(("resource", resource.as_str()));
    }
    let mut hidden = vec![code.clone(), request.verifier.clone()];
    if let Some(secret) = client_secret {
        form.push(("client_secret", secret.expose()));
        hidden.push(secret.clone());
    }
    let body = post(net, &request.token_endpoint, &form, &hidden)
        .await?
        .map_err(|refused| OAuthError::Words(refused.words))?;
    let read = read_reply(&body, now)?;
    Ok(OAuthTokens {
        access_token: read.access_token,
        refresh_token: read.refresh_token,
        expires_at: read.expires_at,
        scopes: read.scopes.unwrap_or_else(|| request.scopes.clone()),
        scopes_wanted: Vec::new(),
        issuer: request.issuer.clone(),
        token_endpoint: request.token_endpoint.to_string(),
        client_id: request.client_id.clone(),
        resource: request.resource.clone(),
        subject: None,
        client: None,
        client_auth: client_auth(client_secret),
    })
}

/// Renews `tokens` with their refresh token, at `now`, as a public client. A rotated refresh
/// token replaces the old one; a reply without one keeps it. [`OAuthError::SignIn`] when the
/// endpoint refused (the grant is spent: sign in again), any other error when it could not be
/// asked.
pub async fn refresh(
    net: &OAuthNet,
    tokens: &OAuthTokens,
    now: Timestamp,
) -> Result<OAuthTokens, OAuthError> {
    refresh_with(net, tokens, None, now).await
}

/// [`refresh`], sending `client_secret` in the form when there is one. Tokens got with a secret
/// ([`ClientAuth::SecretPost`]) and none given now ask for a sign-in again: the secret was
/// cleared.
pub async fn refresh_with(
    net: &OAuthNet,
    tokens: &OAuthTokens,
    client_secret: Option<&SecretText>,
    now: Timestamp,
) -> Result<OAuthTokens, OAuthError> {
    refresh_scoped(net, tokens, client_secret, None, now).await
}

/// [`refresh_with`], asking only `scopes` when given (RFC 6749 § 6: a subset of those the grant
/// holds), so the access token answered carries those alone. Its `scopes` are the reply's, else
/// those asked. `None` asks for the grant's own scopes, as a plain refresh does.
pub async fn refresh_scoped(
    net: &OAuthNet,
    tokens: &OAuthTokens,
    client_secret: Option<&SecretText>,
    scopes: Option<&[String]>,
    now: Timestamp,
) -> Result<OAuthTokens, OAuthError> {
    let Some(refresh_token) = &tokens.refresh_token else {
        return Err(expired());
    };
    if tokens.client_auth == ClientAuth::SecretPost && client_secret.is_none() {
        return Err(OAuthError::SignIn(
            "the client secret this sign-in used is no longer set: sign in again".into(),
        ));
    }
    let endpoint = Url::parse(&tokens.token_endpoint)
        .map_err(|_| OAuthError::Words("the saved sign-in has no usable token endpoint".into()))?;
    let mut form = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token.expose()),
        ("client_id", tokens.client_id.as_str()),
    ];
    if let Some(resource) = &tokens.resource {
        form.push(("resource", resource.as_str()));
    }
    let asked = scopes.map(|s| s.join(" "));
    if let Some(asked) = &asked {
        form.push(("scope", asked.as_str()));
    }
    let mut hidden = vec![refresh_token.clone(), tokens.access_token.clone()];
    if let Some(secret) = client_secret {
        form.push(("client_secret", secret.expose()));
        hidden.push(secret.clone());
    }
    let body = post(net, &endpoint, &form, &hidden)
        .await?
        .map_err(|refused| {
            if refused.failed() {
                OAuthError::Words(format!(
                    "the sign-in could not be renewed now ({}): try again later",
                    refused.words
                ))
            } else {
                OAuthError::SignIn(format!(
                    "the sign-in could not be renewed ({}): sign in again",
                    refused.words
                ))
            }
        })?;
    let read = read_reply(&body, now)?;
    Ok(OAuthTokens {
        access_token: read.access_token,
        refresh_token: read.refresh_token.or_else(|| tokens.refresh_token.clone()),
        expires_at: read.expires_at,
        scopes: read
            .scopes
            .unwrap_or_else(|| scopes.map_or_else(|| tokens.scopes.clone(), <[String]>::to_vec)),
        ..tokens.clone()
    })
}

/// Posts another grant's `form` (a provider's own, such as Meta's long-lived token exchange) to
/// `endpoint` and reads the tokens of its reply at `now`. Every value of `hidden` is removed
/// from the endpoint's words; a refusal is [`OAuthError::Words`].
pub async fn grant(
    net: &OAuthNet,
    endpoint: &Url,
    form: &[(&str, &str)],
    hidden: &[SecretText],
    now: Timestamp,
) -> Result<TokenReply, OAuthError> {
    let body = post(net, endpoint, form, hidden)
        .await?
        .map_err(|refused| OAuthError::Words(refused.words))?;
    let read = read_reply(&body, now)?;
    Ok(TokenReply {
        access_token: read.access_token,
        refresh_token: read.refresh_token,
        expires_at: read.expires_at,
        scopes: read.scopes,
    })
}

/// The tokens of a [`grant`]'s reply. `Debug` never prints a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenReply {
    /// The access token.
    pub access_token: SecretText,
    /// A refresh token, when one was given.
    pub refresh_token: Option<SecretText>,
    /// When the access token expires, when the reply said.
    pub expires_at: Option<Timestamp>,
    /// The scopes granted, when the reply named them.
    pub scopes: Option<Vec<String>>,
}

fn client_auth(client_secret: Option<&SecretText>) -> ClientAuth {
    if client_secret.is_some() {
        ClientAuth::SecretPost
    } else {
        ClientAuth::None
    }
}

/// The error of tokens that lapsed with nothing to renew them.
pub fn expired() -> OAuthError {
    OAuthError::SignIn("the sign-in has expired: sign in again".into())
}

/// A token endpoint's answer that is not a `2xx`.
struct Refused {
    /// Its status.
    status: u16,
    /// Its words, every hidden value removed.
    words: String,
}

impl Refused {
    /// Whether the server failed (a `5xx`, or `429` too many requests) rather than refused the
    /// grant: a renewal is tried again later, the sign-in is not spent.
    fn failed(&self) -> bool {
        self.status >= 500 || self.status == 429
    }
}

/// Posts `form` to the token endpoint: the body of a `2xx`, else the endpoint's answer in
/// words, every value of `hidden` removed from the server's. The outer error is a request
/// that could not be made or answered.
async fn post(
    net: &OAuthNet,
    endpoint: &Url,
    form: &[(&str, &str)],
    hidden: &[SecretText],
) -> Result<Result<Value, Refused>, OAuthError> {
    let reply = net.post_form(endpoint, form).await?;
    if (200..300).contains(&reply.status) {
        return Ok(Ok(reply.body));
    }
    let said = oauth_error(&reply.body).unwrap_or_else(|| format!("{}", reply.status));
    Ok(Err(Refused {
        status: reply.status,
        words: format!(
            "the authorization server refused the token request: {}",
            hide_secrets(&said, hidden)
        ),
    }))
}

/// A token reply, read.
struct Read {
    access_token: SecretText,
    refresh_token: Option<SecretText>,
    expires_at: Option<Timestamp>,
    scopes: Option<Vec<String>>,
}

fn read_reply(body: &Value, now: Timestamp) -> Result<Read, OAuthError> {
    let bad =
        |why: &str| OAuthError::Words(format!("the token endpoint's answer is unusable: {why}"));
    let text = |key: &str| body.get(key).and_then(Value::as_str);
    let access = text("access_token")
        .filter(|t| check_header_value(t).is_ok() && !t.contains(' '))
        .ok_or_else(|| bad("no access token Papote can send"))?;
    let kind = text("token_type").unwrap_or_default();
    if !kind.eq_ignore_ascii_case("bearer") {
        return Err(bad("the token is not a bearer token"));
    }
    let expires_in = match body.get("expires_in") {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.parse().ok(),
        _ => None,
    }
    .filter(|s| *s <= MAX_EXPIRES_IN);
    let expires_at = expires_in
        .and_then(|s| i64::try_from(s).ok())
        .map(|s| Timestamp(now.0.saturating_add(s.saturating_mul(1000))));
    let refresh = text("refresh_token")
        .filter(|t| !t.is_empty())
        .map(SecretText::new);
    let scopes = text("scope").map(|s| s.split_whitespace().map(str::to_owned).collect());
    Ok(Read {
        access_token: SecretText::new(access),
        refresh_token: refresh,
        expires_at,
        scopes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_token_reply_is_read() {
        let read = read_reply(
            &json!({ "access_token": "at-1", "token_type": "bearer", "expires_in": 3600,
                     "refresh_token": "rt-1", "scope": "read write" }),
            Timestamp(1_000),
        )
        .unwrap();
        assert_eq!(read.access_token.expose(), "at-1");
        assert_eq!(read.refresh_token.unwrap().expose(), "rt-1");
        assert_eq!(read.expires_at, Some(Timestamp(3_601_000)));
        assert_eq!(read.scopes.unwrap(), ["read", "write"]);
        let plain = read_reply(
            &json!({ "access_token": "at-1", "token_type": "Bearer", "expires_in": "-5" }),
            Timestamp(0),
        )
        .unwrap();
        assert_eq!((plain.expires_at, plain.scopes), (None, None));
        for bad in [
            json!({ "access_token": "at-1", "token_type": "mac" }),
            json!({ "token_type": "Bearer" }),
            json!({ "access_token": "a b", "token_type": "Bearer" }),
        ] {
            let e = read_reply(&bad, Timestamp(0)).err().unwrap();
            assert!(!format!("{e:?}").contains("at-1"));
        }
    }
}
