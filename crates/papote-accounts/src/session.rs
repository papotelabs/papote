//! One sign-in begun at a provider, waiting for the browser (design: Connected accounts ›
//! 4.2, steps 5 and 6): the callback checked, the code exchanged, Meta's token swapped for a
//! long-lived one, then who signed in asked of the identity endpoint with the token just
//! received.

use crate::{ProviderOAuth, failed, identity};
use async_trait::async_trait;
use papote_core::accounts::catalogue::RefreshKind;
use papote_core::accounts::{AccountError, ConnectSession, Connected, Provider};
use papote_core::oauth::OAuthTokens;
use papote_core::secret_store::SecretText;
use papote_core::time::Timestamp;
use papote_oauth::token::{exchange_with, grant};
use papote_oauth::{AuthorizeRequest, check_callback};

/// A sign-in waiting for its callback. Kept in memory only; `Debug` never prints the verifier
/// or the client secret.
#[derive(Debug)]
pub struct Session {
    oauth: ProviderOAuth,
    provider: &'static Provider,
    request: AuthorizeRequest,
    client_secret: Option<SecretText>,
}

impl Session {
    pub(crate) fn new(
        oauth: ProviderOAuth,
        provider: &'static Provider,
        request: AuthorizeRequest,
        client_secret: Option<SecretText>,
    ) -> Self {
        Self {
            oauth,
            provider,
            request,
            client_secret,
        }
    }

    /// Meta's code gives a short-lived token: it is swapped at once for a long-lived one
    /// (~60 days), with the app's secret. There is no refresh token after.
    async fn long_lived(
        &self,
        mut tokens: OAuthTokens,
        now: Timestamp,
    ) -> Result<OAuthTokens, AccountError> {
        let Some(secret) = &self.client_secret else {
            return Err(AccountError::NeedsOwnClient(format!(
                "{} needs your app's secret to keep the sign-in: enter it in Settings › \
                 Connected accounts › {} › Advanced",
                self.provider.name, self.provider.name
            )));
        };
        let form = [
            ("grant_type", "fb_exchange_token"),
            ("client_id", self.request.client_id.as_str()),
            ("client_secret", secret.expose()),
            ("fb_exchange_token", tokens.access_token.expose()),
        ];
        let hidden = [secret.clone(), tokens.access_token.clone()];
        let reply = grant(
            self.oauth.net(),
            &self.request.token_endpoint,
            &form,
            &hidden,
            now,
        )
        .await
        .map_err(failed)?;
        tokens.access_token = reply.access_token;
        tokens.expires_at = reply.expires_at;
        tokens.refresh_token = None;
        Ok(tokens)
    }
}

/// `query` without its `iss` parameters, for a provider whose issuer is not checked (design
/// § 2: the three of the catalogue). `check_callback` would refuse any `iss` that is not the
/// issuer recorded, and none is.
fn without_iss(query: &str) -> String {
    let kept: Vec<(String, String)> = url::form_urlencoded::parse(query.as_bytes())
        .filter(|(k, _)| k != "iss")
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(kept)
        .finish()
}

#[async_trait]
impl ConnectSession for Session {
    fn address(&self) -> &str {
        self.request.url.as_str()
    }

    fn state(&self) -> Option<&str> {
        Some(self.request.state.as_str())
    }

    async fn finish(&self, query: &str, now: Timestamp) -> Result<Connected, AccountError> {
        let query = match self.provider.issuer {
            Some(_) => query.to_owned(),
            None => without_iss(query),
        };
        let code = check_callback(&self.request, &query)
            .map_err(|e| AccountError::Failed(e.to_string()))?;
        let mut tokens = exchange_with(
            self.oauth.net(),
            &self.request,
            &code,
            self.client_secret.as_ref(),
            now,
        )
        .await
        .map_err(failed)?;
        if self.provider.refresh == RefreshKind::LongLived {
            tokens = self.long_lived(tokens, now).await?;
        }
        let identity = identity::fetch(&self.oauth, self.provider, &tokens.access_token).await?;
        Ok(Connected { tokens, identity })
    }
}
