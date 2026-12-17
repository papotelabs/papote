//! The token endpoint (wiki: External MCP servers › OAuth 2.1, Request, Refresh): the code
//! exchanged for tokens (with the PKCE verifier and the `resource`), and a refresh. Its words
//! never hold the code, the verifier or a token: the server's error is quoted only after they
//! are hidden from it.

use crate::OAuthError;
use crate::authorize::AuthorizeRequest;
use crate::net::{OAuthNet, oauth_error};
use papote_core::link::check::check_header_value;
use papote_core::link::secrets::hide_secrets;
use papote_core::oauth::OAuthTokens;
use papote_core::secret_store::SecretText;
use papote_core::time::Timestamp;
use serde_json::Value;
use url::Url;

/// Longest `expires_in` believed: a year. A larger one (or a negative) is read as unknown, so
/// the server's `401` says when the token lapsed.
const MAX_EXPIRES_IN: u64 = 365 * 24 * 3600;

/// Exchanges `code` from the callback of `request` for tokens, at `now`.
pub async fn exchange(
    net: &OAuthNet,
    request: &AuthorizeRequest,
    code: &SecretText,
    now: Timestamp,
) -> Result<OAuthTokens, OAuthError> {
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code.expose()),
        ("redirect_uri", request.redirect_uri.as_str()),
        ("client_id", request.client_id.as_str()),
        ("code_verifier", request.verifier.expose()),
        ("resource", request.resource.as_str()),
    ];
    let hidden = [code.clone(), request.verifier.clone()];
    let body = post(net, &request.token_endpoint, &form, &hidden)
        .await?
        .map_err(OAuthError::Words)?;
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
    })
}

/// Renews `tokens` with their refresh token, at `now`. A rotated refresh token replaces the
/// old one; a reply without one keeps it. [`OAuthError::SignIn`] when the endpoint refused (the
/// grant is spent: sign in again), any other error when it could not be asked.
pub async fn refresh(
    net: &OAuthNet,
    tokens: &OAuthTokens,
    now: Timestamp,
) -> Result<OAuthTokens, OAuthError> {
    let Some(refresh_token) = &tokens.refresh_token else {
        return Err(expired());
    };
    let endpoint = Url::parse(&tokens.token_endpoint)
        .map_err(|_| OAuthError::Words("the saved sign-in has no usable token endpoint".into()))?;
    let form = [
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token.expose()),
        ("client_id", tokens.client_id.as_str()),
        ("resource", tokens.resource.as_str()),
    ];
    let hidden = [refresh_token.clone(), tokens.access_token.clone()];
    let body = post(net, &endpoint, &form, &hidden).await?.map_err(|why| {
        OAuthError::SignIn(format!(
            "the sign-in could not be renewed ({why}): sign in again"
        ))
    })?;
    let read = read_reply(&body, now)?;
    Ok(OAuthTokens {
        access_token: read.access_token,
        refresh_token: read.refresh_token.or_else(|| tokens.refresh_token.clone()),
        expires_at: read.expires_at,
        scopes: read.scopes.unwrap_or_else(|| tokens.scopes.clone()),
        ..tokens.clone()
    })
}

/// The error of tokens that lapsed with nothing to renew them.
pub fn expired() -> OAuthError {
    OAuthError::SignIn("the sign-in has expired: sign in again".into())
}

/// Posts `form` to the token endpoint: the body of a `2xx`, else the endpoint's refusal in
/// words, every value of `hidden` removed from the server's. The outer error is a request
/// that could not be made or answered.
async fn post(
    net: &OAuthNet,
    endpoint: &Url,
    form: &[(&str, &str)],
    hidden: &[SecretText],
) -> Result<Result<Value, String>, OAuthError> {
    let reply = net.post_form(endpoint, form).await?;
    if (200..300).contains(&reply.status) {
        return Ok(Ok(reply.body));
    }
    let said = oauth_error(&reply.body).unwrap_or_else(|| format!("{}", reply.status));
    Ok(Err(format!(
        "the authorization server refused the token request: {}",
        hide_secrets(&said, hidden)
    )))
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
