//! What an OAuth sign-in leaves (wiki: External MCP servers › Authentication, OAuth 2.1): the
//! tokens and what renewing them needs, kept as one JSON blob in the secret store, and the rules
//! of their use that need no network: when they need renewing ([`OAuthTokens::needs_refresh`]),
//! which scopes the next sign-in asks for ([`OAuthTokens::scopes_to_ask`]), and the token values
//! hidden from a server's words ([`hidden_parts`]).
//!
//! Where the blob is kept is the feature's: an MCP link's is `secret:mcp/<id>.oauth`
//! ([`crate::link::oauth`]), a connected account's `secret:account/<id>.oauth`
//! ([`crate::accounts`]). An MCP link is a public client with PKCE; an account's provider may
//! also want a client secret ([`ClientAuth::SecretPost`]), which is never in the blob.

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
    /// Sent as `Authorization: Bearer <access token>`, to the server the tokens are for only.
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
    /// The `resource` the tokens are for: an MCP link's URL without a trailing slash; `None`
    /// for a provider that takes no `resource` (a connected account). An older blob's string
    /// still reads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
    /// Who signed in, as the provider's identity endpoint named them: a connected account's
    /// subject, checked again on every reconnect. `None` for an MCP link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// Whose client the tokens were issued to: Papote's shipped one or the person's own. `None`
    /// for an MCP link, whose client is typed or registered on the link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<ClientRef>,
    /// How the client authenticates at the token endpoint, so a refresh sends what the sign-in
    /// sent.
    #[serde(default, skip_serializing_if = "ClientAuth::is_none")]
    pub client_auth: ClientAuth,
}

/// Whose OAuth client a sign-in used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClientRef {
    /// The client Papote ships for the provider.
    Shipped,
    /// The client id the person entered for the provider (Settings › Connected accounts ›
    /// Advanced).
    Own,
}

/// How a client authenticates at the token endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClientAuth {
    /// A public client: PKCE only, no secret.
    #[default]
    None,
    /// The client secret is sent in the form (`client_secret_post`).
    SecretPost,
}

impl ClientAuth {
    /// Whether no secret is sent: the default, left out of the blob.
    pub fn is_none(&self) -> bool {
        *self == Self::None
    }
}

impl OAuthTokens {
    /// The blob as the store keeps it. Fails only if the JSON cannot be written, which the
    /// caller reports in its own words.
    pub fn to_secret(&self) -> Result<SecretText, serde_json::Error> {
        serde_json::to_string(self).map(SecretText::new)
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

/// The tokens of an MCP link's sign-in, for the tests of the blob and of what stores it.
#[cfg(test)]
pub(crate) fn sample_tokens() -> OAuthTokens {
    OAuthTokens {
        access_token: SecretText::new("at-0123456789"),
        refresh_token: Some(SecretText::new("rt-0123456789")),
        expires_at: Some(Timestamp(100_000)),
        scopes: vec!["read".into()],
        scopes_wanted: Vec::new(),
        issuer: "https://auth.example".into(),
        token_endpoint: "https://auth.example/token".into(),
        client_id: "papote-1".into(),
        resource: Some("https://mcp.example/mcp".into()),
        subject: None,
        client: None,
        client_auth: ClientAuth::None,
    }
}

#[cfg(test)]
mod tests {
    use super::sample_tokens as tokens;
    use super::*;

    #[test]
    fn an_mcp_blob_keeps_its_shape_and_an_account_blob_reads_back() {
        let mcp = tokens().to_secret().unwrap();
        for absent in ["subject", "client\"", "clientAuth"] {
            assert!(!mcp.expose().contains(absent), "{absent}");
        }
        let account = OAuthTokens {
            resource: None,
            subject: Some("sub-1".into()),
            client: Some(ClientRef::Own),
            client_auth: ClientAuth::SecretPost,
            ..tokens()
        };
        let blob = account.to_secret().unwrap();
        assert!(!blob.expose().contains("resource"));
        assert!(blob.expose().contains("\"clientAuth\":\"secretPost\""));
        assert_eq!(OAuthTokens::from_secret(&blob), Some(account));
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
}
