//! A link's OAuth tokens (wiki: External MCP servers › Authentication, OAuth 2.1): what a
//! sign-in leaves in the secret store, as JSON under `secret:mcp/<id>.oauth`
//! ([`LinkSecret::OAuth`]), and the rules of their use that need no network: when they need
//! renewing ([`OAuthTokens::needs_refresh`]), which scopes the next sign-in asks for
//! ([`OAuthTokens::scopes_to_ask`]), and the token values hidden from a server's words
//! ([`hidden_parts`]).
//!
//! The HTTP of the flow (discovery, registration, the token requests, a refresh) is the
//! client's, `papote-mcp-client`'s `oauth` module, which reads and writes the blob through
//! [`read_tokens`] and [`save_tokens`]. Papote is a public client with PKCE: no client secret.

use super::id::{LinkId, LinkSecret};
use super::ports::LinkError;
use super::secrets::LinkSecrets;
use crate::secret_store::SecretText;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// How long before it expires an access token is renewed: a request never leaves with a token
/// about to lapse on the way.
pub const REFRESH_MARGIN: Duration = Duration::from_secs(60);

/// What a sign-in leaves: the tokens and what renewing them needs. Kept only in the secret
/// store; `Debug` never prints a token ([`SecretText`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthTokens {
    /// Sent as `Authorization: Bearer <access token>`, to the link's own server only.
    pub access_token: SecretText,
    /// Renews the access token; `None` when the server gave none (sign in again once it
    /// expires). A rotated one replaces this at once.
    #[serde(default)]
    pub refresh_token: Option<SecretText>,
    /// When the access token expires (from `expires_in`); `None` when the server did not say.
    #[serde(default)]
    pub expires_at: Option<Timestamp>,
    /// The scopes granted.
    #[serde(default)]
    pub scopes: Vec<String>,
    /// Scopes a server named in a `403 insufficient_scope` since the sign-in: the next sign-in
    /// asks for these and [`OAuthTokens::scopes`] together.
    #[serde(default)]
    pub scopes_wanted: Vec<String>,
    /// The authorization server's issuer, as its metadata named it.
    pub issuer: String,
    /// Where a refresh is posted.
    pub token_endpoint: String,
    /// The client id the tokens were issued to: typed, or got by dynamic registration.
    pub client_id: String,
    /// The `resource` the tokens are for: the link's URL without a trailing slash.
    pub resource: String,
}

impl OAuthTokens {
    /// The blob as the store keeps it.
    pub fn to_secret(&self) -> Result<SecretText, LinkError> {
        serde_json::to_string(self)
            .map(SecretText::new)
            .map_err(|_| LinkError::Failed("the sign-in could not be kept".into()))
    }

    /// The blob read back; `None` for one that is not this shape (a corrupt or older value),
    /// which reads as "not signed in".
    pub fn from_secret(value: &SecretText) -> Option<Self> {
        serde_json::from_str(value.expose()).ok()
    }

    /// Whether the access token expires within `margin` of `now`. A token of unknown expiry
    /// never does: the server's `401` says when it has.
    pub fn expires_within(&self, now: Timestamp, margin: Duration) -> bool {
        let margin = i64::try_from(margin.as_millis()).unwrap_or(i64::MAX);
        self.expires_at
            .is_some_and(|at| at.0 <= now.0.saturating_add(margin))
    }

    /// Whether a request sent at `now` should renew the token first: it expires within
    /// [`REFRESH_MARGIN`] and there is a refresh token to renew it with.
    pub fn needs_refresh(&self, now: Timestamp) -> bool {
        self.refresh_token.is_some() && self.expires_within(now, REFRESH_MARGIN)
    }

    /// Records `named`, the scopes a `403 insufficient_scope` asked for, for the next sign-in.
    /// Whether anything new was added.
    pub fn want_scopes<'a>(&mut self, named: impl IntoIterator<Item = &'a str>) -> bool {
        let before = self.scopes_wanted.len();
        for scope in named {
            if !scope.is_empty() && !self.scopes_wanted.iter().any(|s| s == scope) {
                self.scopes_wanted.push(scope.to_owned());
            }
        }
        self.scopes_wanted.len() != before
    }

    /// The scopes a sign-in again asks for: those granted and those wanted since, once each, in
    /// that order.
    pub fn scopes_to_ask(&self) -> Vec<String> {
        let mut scopes: Vec<String> = Vec::new();
        for scope in self.scopes.iter().chain(&self.scopes_wanted) {
            if !scopes.contains(scope) {
                scopes.push(scope.clone());
            }
        }
        scopes
    }
}

/// `link`'s tokens, read now. `None` when it was never signed in, or its blob does not read
/// (never a panic); a locked store is [`LinkError::SecretStoreLocked`].
pub async fn read_tokens(
    secrets: &dyn LinkSecrets,
    link: &LinkId,
) -> Result<Option<OAuthTokens>, LinkError> {
    let value = secrets.get(link, LinkSecret::OAuth).await?;
    Ok(value.as_ref().and_then(OAuthTokens::from_secret))
}

/// Replaces `link`'s tokens with `tokens`.
pub async fn save_tokens(
    secrets: &dyn LinkSecrets,
    link: &LinkId,
    tokens: &OAuthTokens,
) -> Result<(), LinkError> {
    secrets
        .put(link, LinkSecret::OAuth, Some(&tokens.to_secret()?))
        .await
}

/// The token values inside `value` when it is an OAuth blob: the store's values are hidden
/// whole, and a blob's whole JSON is never what a server echoes, its tokens are.
pub fn hidden_parts(value: &SecretText) -> Vec<SecretText> {
    OAuthTokens::from_secret(value)
        .map(|t| {
            t.refresh_token
                .into_iter()
                .chain([t.access_token])
                .collect()
        })
        .unwrap_or_default()
}

/// `values` and the tokens inside the OAuth blobs among them ([`hidden_parts`]): what a
/// server's words are cleaned of.
pub fn with_hidden_parts(values: Vec<SecretText>) -> Vec<SecretText> {
    let parts: Vec<SecretText> = values.iter().flat_map(hidden_parts).collect();
    values.into_iter().chain(parts).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::block_on;
    use crate::link::fake_secrets::FakeLinkSecrets;

    fn tokens() -> OAuthTokens {
        OAuthTokens {
            access_token: SecretText::new("at-0123456789"),
            refresh_token: Some(SecretText::new("rt-0123456789")),
            expires_at: Some(Timestamp(100_000)),
            scopes: vec!["read".into()],
            scopes_wanted: Vec::new(),
            issuer: "https://auth.example".into(),
            token_endpoint: "https://auth.example/token".into(),
            client_id: "papote-1".into(),
            resource: "https://mcp.example/mcp".into(),
        }
    }

    #[test]
    fn the_blob_reads_back_and_a_corrupt_one_is_not_signed_in() {
        let t = tokens();
        let secret = t.to_secret().unwrap();
        assert!(
            secret
                .expose()
                .contains("\"accessToken\":\"at-0123456789\"")
        );
        assert_eq!(OAuthTokens::from_secret(&secret), Some(t));
        assert_eq!(
            OAuthTokens::from_secret(&SecretText::new("{not json")),
            None
        );
        assert_eq!(OAuthTokens::from_secret(&SecretText::new("{}")), None);
        assert!(!format!("{:?}", tokens()).contains("at-0123456789"));
    }

    #[test]
    fn a_token_is_renewed_a_minute_before_it_expires() {
        let t = tokens();
        assert!(!t.needs_refresh(Timestamp(39_999)));
        assert!(t.needs_refresh(Timestamp(40_000)));
        assert!(t.needs_refresh(Timestamp(200_000)));
        let no_refresh = OAuthTokens {
            refresh_token: None,
            ..tokens()
        };
        assert!(no_refresh.expires_within(Timestamp(200_000), REFRESH_MARGIN));
        assert!(!no_refresh.needs_refresh(Timestamp(200_000)));
        let unknown = OAuthTokens {
            expires_at: None,
            ..tokens()
        };
        assert!(!unknown.needs_refresh(Timestamp(i64::MAX)));
    }

    #[test]
    fn a_sign_in_again_asks_for_the_union_of_scopes() {
        let mut t = tokens();
        assert!(t.want_scopes(["write", "read", "write", ""]));
        assert!(!t.want_scopes(["write"]));
        assert_eq!(t.scopes_to_ask(), ["read", "write"]);
    }

    #[test]
    fn the_tokens_of_a_blob_are_hidden() {
        let blob = tokens().to_secret().unwrap();
        let other = SecretText::new("plain-value");
        let all = with_hidden_parts(vec![blob.clone(), other.clone()]);
        let shown: Vec<&str> = all.iter().map(SecretText::expose).collect();
        assert!(shown.contains(&"at-0123456789") && shown.contains(&"rt-0123456789"));
        assert!(shown.contains(&"plain-value") && shown.contains(&blob.expose()));
        assert!(hidden_parts(&other).is_empty());
    }

    #[test]
    fn tokens_are_read_and_saved_through_the_port() {
        let secrets = FakeLinkSecrets::default();
        let id = LinkId::parse("acme").unwrap();
        assert_eq!(block_on(read_tokens(&secrets, &id)).unwrap(), None);
        block_on(save_tokens(&secrets, &id, &tokens())).unwrap();
        assert_eq!(
            block_on(read_tokens(&secrets, &id)).unwrap(),
            Some(tokens())
        );
        let junk = SecretText::new("junk");
        block_on(secrets.put(&id, LinkSecret::OAuth, Some(&junk))).unwrap();
        assert_eq!(block_on(read_tokens(&secrets, &id)).unwrap(), None);
        secrets.set_locked(true);
        assert_eq!(
            block_on(read_tokens(&secrets, &id)),
            Err(LinkError::SecretStoreLocked)
        );
    }
}
