//! Renewing a link's access token (wiki: External MCP servers › OAuth 2.1, Refresh): 60
//! seconds before it expires, or once after a `401` to a request that carried it; one renewal
//! at a time per link, a second waiter reading the blob again after its turn and using the
//! token the first one got; a rotated refresh token saved at once. A refusal by the token
//! endpoint, or no refresh token, is [`Fault::SignIn`]: the link **needs sign-in**.

use super::token::{expired, refresh};
use super::{OAuthNet, now};
use crate::fault::Fault;
use papote_core::link::oauth::{OAuthTokens, read_tokens, save_tokens};
use papote_core::link::secrets::NOT_SIGNED_IN;
use papote_core::link::{LinkError, LinkId, LinkSecrets};
use papote_core::secret_store::{SecretText, saved};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

/// What renews one link's tokens: the way to its token endpoint and the link's turn, shared by
/// every connection of the link ([`crate::HttpMcpClient`] keeps one turn per link).
#[derive(Clone, Default)]
pub(crate) struct Renewal {
    net: OAuthNet,
    turn: Arc<Mutex<()>>,
}

impl Renewal {
    /// Renewals through `net`, one at a time by `turn`.
    pub(crate) fn new(net: OAuthNet, turn: Arc<Mutex<()>>) -> Self {
        Self { net, turn }
    }

    /// The tokens to send now: those saved, renewed first when they expire within the margin
    /// and can be. A renewal that could not reach the endpoint lets a token not yet expired go
    /// out as it is.
    pub(crate) async fn current(
        &self,
        secrets: &dyn LinkSecrets,
        link: &LinkId,
    ) -> Result<OAuthTokens, Fault> {
        let tokens = read(secrets, link).await?;
        if !tokens.needs_refresh(now()) {
            return Ok(tokens);
        }
        match self.renew(secrets, link, &tokens.access_token).await {
            Err(fault) if !is_sign_in(&fault) && !tokens.expires_within(now(), Duration::ZERO) => {
                Ok(tokens)
            }
            other => other,
        }
    }

    /// The tokens after the server refused `sent` with a `401`: renewed now, or by another
    /// request meanwhile.
    pub(crate) async fn after_rejection(
        &self,
        secrets: &dyn LinkSecrets,
        link: &LinkId,
        sent: &SecretText,
    ) -> Result<OAuthTokens, Fault> {
        self.renew(secrets, link, sent).await
    }

    /// Records `scopes`, named by a `403 insufficient_scope`, for the next sign-in. Best effort:
    /// the request fails with the server's words whatever happens here.
    pub(crate) async fn want_scopes(
        &self,
        secrets: &dyn LinkSecrets,
        link: &LinkId,
        scopes: &[String],
    ) {
        let _turn = self.turn.lock().await;
        if let Ok(Some(mut tokens)) = read_tokens(secrets, link).await
            && tokens.want_scopes(scopes.iter().map(String::as_str))
        {
            let _ = save_tokens(secrets, link, &tokens).await;
        }
    }

    /// Renews the tokens whose access token is `stale`, in the link's turn. When the saved one
    /// is no longer `stale`, another request renewed it: it is used as it is.
    async fn renew(
        &self,
        secrets: &dyn LinkSecrets,
        link: &LinkId,
        stale: &SecretText,
    ) -> Result<OAuthTokens, Fault> {
        let _turn = self.turn.lock().await;
        let tokens = read(secrets, link).await?;
        if tokens.access_token != *stale {
            return Ok(tokens);
        }
        if tokens.refresh_token.is_none() {
            return Err(expired().into());
        }
        let renewed = refresh(&self.net, &tokens, now()).await?;
        let kept = save_tokens(secrets, link, &renewed).await;
        // Saved but not sure to survive a power cut: the store holds the new tokens (a rotated
        // refresh token included), so they are used; the request never fails for it, the doubt
        // goes to the log, in constant words: neither the link's id nor the error.
        if saved(kept).map_err(Fault::Credential)?.is_some() {
            eprintln!(
                "papote-mcp-client: a link's token was renewed and saved, but it may not survive \
                 a power cut: the secret store's folder could not be flushed to disk"
            );
        }
        Ok(renewed)
    }
}

async fn read(secrets: &dyn LinkSecrets, link: &LinkId) -> Result<OAuthTokens, Fault> {
    read_tokens(secrets, link)
        .await
        .map_err(Fault::Credential)?
        .ok_or_else(|| Fault::Credential(LinkError::NeedsSignIn(NOT_SIGNED_IN.into())))
}

fn is_sign_in(fault: &Fault) -> bool {
    matches!(
        fault,
        Fault::SignIn(..) | Fault::Credential(LinkError::NeedsSignIn(_))
    )
}
