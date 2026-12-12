//! A link's authentication on the wire (wiki: External MCP servers › Authentication): the
//! header its kind sends, `Authorization: Bearer <token>`, `<name>: <value>` or, for OAuth,
//! `Authorization: Bearer <access token>`, read from the secret store at **each** request
//! through the core's [`LinkSecrets`] port and kept nowhere: not on the connection, not in the
//! link record. An OAuth token about to expire is renewed first, and one the server refused is
//! renewed once ([`Renewal`]).
//!
//! It is added only by [`crate::transport::Transport`], which posts only to the link's own URL
//! and follows no redirect, so the credential reaches no other origin. The header value is
//! marked sensitive, so `reqwest` never prints it.

use crate::fault::Fault;
use crate::oauth::SignInChallenge;
use crate::oauth::renew::Renewal;
use papote_core::link::record::LinkAuth;
use papote_core::link::secrets::{Credential, credential, hide_secrets, oauth_credential};
use papote_core::link::{Link, LinkId, LinkSecrets};
use papote_core::secret_store::SecretText;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::Value;
use std::sync::Arc;

/// How one link authenticates: its kind and header name as the connection was made for, and
/// where its value is read.
#[derive(Clone)]
pub(crate) struct Auth {
    link: LinkId,
    kind: LinkAuth,
    header_name: Option<String>,
    secrets: Arc<dyn LinkSecrets>,
    renewal: Renewal,
}

impl Auth {
    /// `link`'s authentication, its value read from `secrets` when a request is sent; an OAuth
    /// token renewed through a renewal of its own (strict network rules, its own turn).
    pub(crate) fn new(link: &Link, secrets: Arc<dyn LinkSecrets>) -> Self {
        Self::with_renewal(link, secrets, Renewal::default())
    }

    /// [`Auth::new`], an OAuth token renewed by `renewal`, whose turn the link's other
    /// connections share.
    pub(crate) fn with_renewal(
        link: &Link,
        secrets: Arc<dyn LinkSecrets>,
        renewal: Renewal,
    ) -> Self {
        Self {
            link: link.id.clone(),
            kind: link.auth,
            header_name: link.header_name.clone(),
            secrets,
            renewal,
        }
    }

    /// Whether `link` still authenticates this way (an edited kind or header name is another
    /// connection).
    pub(crate) fn serves(&self, link: &Link) -> bool {
        self.kind == link.auth && self.header_name == link.header_name
    }

    /// Adds the link's credential to `headers`, read now; for OAuth, renewed first when it is
    /// about to expire. A value not set asks for one
    /// ([`papote_core::link::LinkError::NeedsSignIn`]); a locked store fails in its own words.
    /// Answers the OAuth access token sent, for [`Auth::renew_after`].
    pub(crate) async fn add_to(
        &self,
        headers: &mut HeaderMap,
    ) -> Result<Option<SecretText>, Fault> {
        let (found, sent) = if self.kind == LinkAuth::OAuth {
            let tokens = self
                .renewal
                .current(self.secrets.as_ref(), &self.link)
                .await?;
            let found = oauth_credential(&tokens).map_err(Fault::Credential)?;
            (found, Some(tokens.access_token))
        } else {
            let found = credential(
                self.secrets.as_ref(),
                &self.link,
                self.kind,
                self.header_name.as_deref(),
            )
            .await
            .map_err(Fault::Credential)?;
            let Some(found) = found else {
                return Ok(None);
            };
            (found, None)
        };
        insert(headers, &found)?;
        Ok(sent)
    }

    /// After a `401` to a request that carried the OAuth access token `sent`: renews it once
    /// (or takes the one another request renewed meanwhile). [`Fault::SignIn`] when it cannot.
    pub(crate) async fn renew_after(&self, sent: &SecretText) -> Result<(), Fault> {
        self.renewal
            .after_rejection(self.secrets.as_ref(), &self.link, sent)
            .await
            .map(drop)
    }

    /// After a `403 insufficient_scope` to an OAuth request: the scopes the server named are
    /// kept for the next sign-in.
    pub(crate) async fn want_scopes(&self, challenge: &SignInChallenge) {
        self.renewal
            .want_scopes(self.secrets.as_ref(), &self.link, &challenge.scopes())
            .await;
    }
}

/// Puts `found` into `headers`, its value marked sensitive.
fn insert(headers: &mut HeaderMap, found: &Credential) -> Result<(), Fault> {
    // Neither error quotes the value: the core checked both already.
    let cannot = || Fault::Words("the link's credential cannot be sent as a header".into());
    let name = HeaderName::from_bytes(found.name.as_bytes()).map_err(|_| cannot())?;
    let mut value = HeaderValue::from_str(found.value.expose()).map_err(|_| cannot())?;
    value.set_sensitive(true);
    headers.insert(name, value);
    Ok(())
}

/// Hides every value of `hidden` in the strings of a server's result (wiki: a secret never
/// appears in a tool result), but in `data` and `blob`, an image's or a resource's bytes.
pub(crate) fn hide_in_result(result: &mut Value, hidden: &[SecretText]) {
    if hidden.is_empty() {
        return;
    }
    match result {
        Value::String(text) => {
            if hidden.iter().any(|h| text.contains(h.expose())) {
                *text = hide_secrets(text, hidden);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| hide_in_result(v, hidden)),
        Value::Object(fields) => {
            for (key, value) in fields.iter_mut() {
                if key != "data" && key != "blob" {
                    hide_in_result(value, hidden);
                }
            }
        }
        _ => {}
    }
}
