//! The network side of the connected accounts (design: Connected accounts › 3, 4): the core's
//! [`AccountOAuth`] port over `papote-oauth`. [`ProviderOAuth`] begins a sign-in at a
//! catalogue provider (PKCE `S256`, a random `state`, no `resource`, the provider's own
//! parameters), and its session ([`session`]) checks the browser's callback, exchanges the
//! code (with the client secret when the provider wants one), swaps Meta's token for a
//! long-lived one, and asks the identity endpoint who signed in ([`identity`]). It also renews
//! tokens and revokes them ([`revoke`]).
//!
//! Every request goes through [`OAuthNet`]: `https`, public addresses, no redirect, a reply
//! held to 64 KiB and a request to 10 s. No word of an error holds a token, a code, the
//! verifier or a client secret: the endpoints' words are cleaned of them first.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod identity;
pub mod revoke;
pub mod session;

#[cfg(test)]
mod tests;

use async_trait::async_trait;
use papote_core::accounts::{AccountError, AccountOAuth, ConnectPlan, ConnectSession, Provider};
use papote_core::oauth::OAuthTokens;
use papote_core::secret_store::SecretText;
use papote_core::time::Timestamp;
use papote_oauth::token::{refresh_scoped, refresh_with};
use papote_oauth::{AuthorizeParams, AuthorizeRequest, Endpoints, OAuthError, OAuthNet};
use url::Url;

/// The providers' endpoints over the network. Cheap to clone.
#[derive(Debug, Clone, Default)]
pub struct ProviderOAuth {
    net: OAuthNet,
    /// In tests, where every catalogue address is sent instead (its path and query kept).
    rebase: Option<Url>,
}

impl ProviderOAuth {
    /// The strict way: the catalogue's addresses, `https` and public only.
    pub fn new() -> Self {
        Self::default()
    }

    /// Every catalogue address sent to `base` (`http://127.0.0.1:<port>`) instead, its path
    /// and query kept: the tests' fake provider.
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_tests(base: &str) -> Self {
        Self {
            net: OAuthNet::for_tests(),
            rebase: Url::parse(base).ok(),
        }
    }

    /// The address of the catalogue's `address`.
    pub(crate) fn address(&self, address: &str) -> Result<Url, AccountError> {
        let mut url = Url::parse(address).map_err(|_| {
            AccountError::Failed(format!("the catalogue's address {address} is not valid"))
        })?;
        if let Some(base) = &self.rebase {
            // Both are `http` or `https`: the scheme, host and port always take.
            let _ = url.set_scheme(base.scheme());
            let _ = url.set_host(base.host_str());
            let _ = url.set_port(base.port());
        }
        self.net.check(&url).map_err(failed)?;
        Ok(url)
    }

    pub(crate) fn net(&self) -> &OAuthNet {
        &self.net
    }
}

/// A flow's error, in words for the person.
pub(crate) fn failed(error: OAuthError) -> AccountError {
    AccountError::Failed(error.to_string())
}

/// A renewal's error: the provider refused (sign in again), or could not be asked (later).
fn renewal_error(error: OAuthError) -> AccountError {
    match error {
        OAuthError::SignIn(words) => AccountError::NeedsSignIn(words),
        other => AccountError::Unavailable(other.to_string()),
    }
}

#[async_trait]
impl AccountOAuth for ProviderOAuth {
    fn begin(&self, plan: ConnectPlan) -> Result<Box<dyn ConnectSession>, AccountError> {
        let provider = plan.provider;
        let endpoints = Endpoints {
            authorize: self.address(provider.authorize)?,
            token: self.address(provider.token)?,
            issuer: provider.issuer.unwrap_or_default().to_owned(),
            iss_in_response: provider.iss_in_response,
        };
        let request = AuthorizeRequest::with(
            &endpoints,
            AuthorizeParams {
                client_id: plan.client.id,
                redirect_uri: plan.redirect_uri,
                resource: None,
                scopes: plan.scopes,
                extra: plan.extra,
            },
        )
        .map_err(failed)?;
        Ok(Box::new(session::Session::new(
            self.clone(),
            provider,
            request,
            plan.client.secret,
        )))
    }

    async fn refresh(
        &self,
        _provider: &'static Provider,
        tokens: &OAuthTokens,
        client_secret: Option<&SecretText>,
        now: Timestamp,
    ) -> Result<OAuthTokens, AccountError> {
        refresh_with(&self.net, tokens, client_secret, now)
            .await
            .map_err(renewal_error)
    }

    async fn narrow(
        &self,
        _provider: &'static Provider,
        tokens: &OAuthTokens,
        client_secret: Option<&SecretText>,
        scopes: &[String],
        now: Timestamp,
    ) -> Result<OAuthTokens, AccountError> {
        refresh_scoped(&self.net, tokens, client_secret, Some(scopes), now)
            .await
            .map_err(renewal_error)
    }

    async fn revoke(
        &self,
        provider: &'static Provider,
        tokens: &OAuthTokens,
    ) -> Result<(), AccountError> {
        revoke::revoke(self, provider, tokens).await
    }
}
