//! A link's credentials (wiki: External MCP servers › Authentication; Secrets): the port
//! [`LinkSecrets`] through which the core, the server and the client set, read and remove them,
//! so a value never enters the link record, Activity, a log, a card, a result or an error.
//!
//! They are kept in the secret store under the owner [`LINK_OWNER`]: `secret:mcp/<id>.token`
//! for a bearer token, `secret:mcp/<id>.header` for a custom header's value,
//! `secret:mcp/<id>.oauth` for a sign-in's tokens ([`super::oauth`]); the header's
//! **name** stays a plain field of the link ([`Link::header_name`]). The port is implemented by
//! [`crate::secret_store::service::SecretService`], so a locked store answers the store's own
//! "locked" words ([`LinkError::SecretStoreLocked`]) and the shell offers its usual unlock.
//!
//! The client asks for a link's [`credential`] at **each** request and keeps nothing of it, and
//! hides every stored value from the words a server sends back ([`hide_secrets`]).

use super::check::check_header_value;
use super::field::LinkField;
use super::id::{LINK_OWNER, LinkId, LinkSecret};
use super::oauth::{OAuthTokens, read_tokens};
use super::ports::LinkError;
use super::record::{Link, LinkAuth};
use crate::secret_store::{MAX_VALUE_BYTES, SecretKey, SecretText, saved};
use async_trait::async_trait;

/// Shortest stored value hidden from a server's words: a shorter one would blank ordinary words
/// of an answer (`true`, `none`) without protecting anything worth a secret.
pub const MIN_HIDDEN_CHARS: usize = 6;

/// What replaces a hidden value.
pub const HIDDEN: &str = "‹hidden›";

/// The credentials of the links, in the secret store. Every method answers
/// [`LinkError::SecretStoreLocked`] while the store is locked, never "not set".
#[async_trait]
pub trait LinkSecrets: Send + Sync {
    /// The value of `link`'s `secret`; `None` when it has none.
    async fn get(&self, link: &LinkId, secret: LinkSecret)
    -> Result<Option<SecretText>, LinkError>;

    /// Sets `link`'s `secret` to `value`, or clears it with `None`. The value's rules
    /// ([`check_credential`]) are the caller's to apply first; the store refuses only an empty
    /// value or one over [`MAX_VALUE_BYTES`].
    async fn put(
        &self,
        link: &LinkId,
        secret: LinkSecret,
        value: Option<&SecretText>,
    ) -> Result<(), LinkError>;

    /// Which of `link`'s secrets hold a value: names only, for "whether each is set".
    async fn which_set(&self, link: &LinkId) -> Result<Vec<LinkSecret>, LinkError>;

    /// Every value the store holds, of any owner, at least [`MIN_HIDDEN_CHARS`] long: what a
    /// server's words are cleaned of ([`hide_secrets`]). Empty while the store is locked (no
    /// value could have been sent then).
    async fn values_to_hide(&self) -> Vec<SecretText>;

    /// Removes all of `link`'s secrets, as removing the link does. A removal saved but not sure
    /// to survive a power cut ([`LinkError::was_saved`]) does not stop the others: the doubt is
    /// answered once all are removed.
    async fn clear_all(&self, link: &LinkId) -> Result<(), LinkError> {
        let mut unsure = None;
        for secret in LinkSecret::ALL {
            unsure = unsure.or(saved(self.put(link, secret, None).await)?);
        }
        unsure.map_or(Ok(()), Err)
    }
}

/// The store's key of `link`'s `secret`: `secret:mcp/<id>.<what>`.
pub fn secret_key(link: &LinkId, secret: LinkSecret) -> SecretKey {
    SecretKey::link(link, secret)
}

/// Which secret, if any, `link`'s `secret:mcp/…` `key` is.
pub fn link_secret_of(link: &LinkId, key: &SecretKey) -> Option<LinkSecret> {
    if key.owner() != LINK_OWNER {
        return None;
    }
    LinkSecret::ALL
        .into_iter()
        .find(|s| s.id_for(link) == key.id())
}

/// The secret a link of kind `auth` keeps its credential in, when the person types one:
/// `None` for no authentication, and for OAuth, whose tokens come from a sign-in.
pub fn typed_secret(auth: LinkAuth) -> Option<LinkSecret> {
    match auth {
        LinkAuth::Bearer => Some(LinkSecret::Token),
        LinkAuth::Header => Some(LinkSecret::Header),
        LinkAuth::None | LinkAuth::OAuth => None,
    }
}

/// Whether `value` may be the credential of a link of kind `auth`: it goes into a header, so it
/// is visible ASCII (spaces inside allowed), at most [`MAX_VALUE_BYTES`]. Refused for a kind
/// that keeps no typed credential.
pub fn check_credential(auth: LinkAuth, value: &SecretText) -> Result<(), String> {
    if typed_secret(auth).is_none() {
        return Err("this kind of authentication takes no token or header value".into());
    }
    if value.expose().len() > MAX_VALUE_BYTES {
        return Err(format!(
            "a secret's value is at most {MAX_VALUE_BYTES} bytes"
        ));
    }
    check_header_value(value.expose())
}

/// Saves the credential the person typed for `link`, under the secret its kind keeps
/// ([`typed_secret`]), after [`check_credential`]. A bad value is [`LinkError::Invalid`],
/// whose words never quote it.
pub async fn set_credential(
    secrets: &dyn LinkSecrets,
    link: &Link,
    value: &SecretText,
) -> Result<(), LinkError> {
    check_credential(link.auth, value)
        .map_err(|words| LinkError::field(LinkField::Secret, words))?;
    let Some(secret) = typed_secret(link.auth) else {
        return Err(LinkError::field(
            LinkField::Secret,
            "this kind of authentication takes no token or header value",
        ));
    };
    secrets.put(&link.id, secret, Some(value)).await
}

/// The header a request carries to authenticate: its name and its value. The value's `Debug`
/// is redacted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credential {
    /// `Authorization`, or the link's own header name.
    pub name: String,
    /// `Bearer <token>`, or the header's value.
    pub value: SecretText,
}

/// The header a request to link `id` of kind `auth` (with `header_name` for a custom header)
/// carries, read now from `secrets`: `None` for no authentication. A token or value not set
/// is [`LinkError::NeedsSignIn`] (the person sets it on the link's page), a locked store
/// [`LinkError::SecretStoreLocked`]. For OAuth it is the access token of the blob
/// ([`read_tokens`]) as it stands: renewing it needs HTTP and is the client's
/// ([`OAuthTokens::needs_refresh`]); no blob is "not signed in yet".
pub async fn credential(
    secrets: &dyn LinkSecrets,
    id: &LinkId,
    auth: LinkAuth,
    header_name: Option<&str>,
) -> Result<Option<Credential>, LinkError> {
    let (secret, missing) = match auth {
        LinkAuth::None => return Ok(None),
        LinkAuth::OAuth => {
            let tokens = read_tokens(secrets, id)
                .await?
                .ok_or_else(|| LinkError::NeedsSignIn(NOT_SIGNED_IN.into()))?;
            return oauth_credential(&tokens).map(Some);
        }
        LinkAuth::Bearer => (LinkSecret::Token, "no token is set for this link"),
        LinkAuth::Header => (LinkSecret::Header, "no header value is set for this link"),
    };
    let value = secrets
        .get(id, secret)
        .await?
        .ok_or_else(|| LinkError::NeedsSignIn(missing.into()))?;
    let unusable =
        || LinkError::Failed("the link's saved credential cannot be sent as a header".into());
    check_header_value(value.expose()).map_err(|_| unusable())?;
    Ok(Some(match auth {
        LinkAuth::Bearer => Credential {
            name: "Authorization".into(),
            value: SecretText::new(format!("Bearer {}", value.expose())),
        },
        _ => Credential {
            name: header_name.ok_or_else(unusable)?.to_owned(),
            value,
        },
    }))
}

/// What a link of kind OAuth with no tokens says: the person signs in on its page.
pub const NOT_SIGNED_IN: &str = "this link is not signed in yet";

/// The `Authorization: Bearer <access token>` header of `tokens`. A token that cannot be a
/// header asks for a sign-in again; the words never quote it.
pub fn oauth_credential(tokens: &OAuthTokens) -> Result<Credential, LinkError> {
    check_header_value(tokens.access_token.expose()).map_err(|_| {
        LinkError::NeedsSignIn("the server's access token cannot be sent as a header".into())
    })?;
    Ok(Credential {
        name: "Authorization".into(),
        value: SecretText::new(format!("Bearer {}", tokens.access_token.expose())),
    })
}

/// `text` with every occurrence of a value of `hidden` replaced by [`HIDDEN`], the longest
/// first; values shorter than [`MIN_HIDDEN_CHARS`] are left. When `text` was cut (it ends with
/// `…`), a value's beginning left just before the cut is hidden too.
pub fn hide_secrets(text: &str, hidden: &[SecretText]) -> String {
    let mut values: Vec<&str> = hidden
        .iter()
        .map(SecretText::expose)
        .filter(|v| v.chars().count() >= MIN_HIDDEN_CHARS)
        .collect();
    values.sort_by_key(|v| std::cmp::Reverse(v.len()));
    let mut out = text.to_owned();
    for value in &values {
        out = out.replace(value, HIDDEN);
    }
    if let Some(body) = out.strip_suffix('…') {
        let cut = values.iter().filter_map(|v| cut_start(body, v)).min();
        if let Some(at) = cut {
            out = format!("{}{HIDDEN}…", &body[..at]);
        }
    }
    out
}

/// Where in `body` a beginning of `value` of at least [`MIN_HIDDEN_CHARS`] characters ends it.
fn cut_start(body: &str, value: &str) -> Option<usize> {
    value
        .char_indices()
        .map(|(i, _)| i)
        .skip(MIN_HIDDEN_CHARS)
        .chain(std::iter::once(value.len()))
        .filter(|&end| body.ends_with(&value[..end]))
        .max()
        .map(|end| body.len() - end)
}

#[cfg(test)]
#[path = "secrets_tests.rs"]
mod tests;
