//! Withdrawing a grant at the provider on sign-out (design: Connected accounts › 4.7): RFC 7009
//! with the refresh token (else the access token), or Meta's `DELETE /me/permissions`. Best
//! effort: the caller removes the account whatever this answers.

use crate::{ProviderOAuth, failed};
use papote_core::accounts::catalogue::Revoke;
use papote_core::accounts::{AccountError, Provider};
use papote_core::link::secrets::hide_secrets;
use papote_core::oauth::OAuthTokens;
use papote_oauth::net::oauth_error;

/// Revokes `tokens` at `provider`.
pub async fn revoke(
    oauth: &ProviderOAuth,
    provider: &'static Provider,
    tokens: &OAuthTokens,
) -> Result<(), AccountError> {
    let hidden: Vec<_> = tokens
        .refresh_token
        .iter()
        .cloned()
        .chain([tokens.access_token.clone()])
        .collect();
    let reply = match provider.revoke {
        Revoke::Rfc7009(address) => {
            let url = oauth.address(address)?;
            let token = tokens
                .refresh_token
                .as_ref()
                .unwrap_or(&tokens.access_token);
            let reply = oauth
                .net()
                .post_form(&url, &[("token", token.expose())])
                .await
                .map_err(failed)?;
            // A token already invalid has no grant left to withdraw.
            if oauth_error(&reply.body).is_some_and(|e| e.starts_with("invalid_token")) {
                return Ok(());
            }
            reply
        }
        Revoke::MetaPermissions(address) => {
            let url = oauth.address(address)?;
            oauth
                .net()
                .delete_bearer(&url, &tokens.access_token)
                .await
                .map_err(failed)?
        }
        Revoke::None => {
            return Err(AccountError::Failed(format!(
                "{} has no revoke Papote can call",
                provider.name
            )));
        }
    };
    if (200..300).contains(&reply.status) {
        return Ok(());
    }
    let said = oauth_error(&reply.body).unwrap_or_else(|| reply.status.to_string());
    Err(AccountError::Failed(format!(
        "{} refused the revoke: {}",
        provider.name,
        hide_secrets(&said, &hidden)
    )))
}
