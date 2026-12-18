//! A link's OAuth tokens (wiki: External MCP servers › Authentication, OAuth 2.1): what a
//! sign-in leaves in the secret store, as JSON under `secret:mcp/<id>.oauth`
//! ([`LinkSecret::OAuth`]), read and written through [`read_tokens`] and [`save_tokens`].
//!
//! The blob and the rules of its use that need no network ([`OAuthTokens`], [`REFRESH_MARGIN`],
//! [`hidden_parts`]) are shared with every OAuth sign-in, in [`crate::oauth::tokens`], and
//! re-exported here. The HTTP of the flow is `papote-oauth`'s, with the MCP-specific parts
//! (discovery, registration, a link's renewal) in `papote-mcp-client`'s `oauth` module.

use super::id::{LinkId, LinkSecret};
use super::ports::LinkError;
use super::secrets::LinkSecrets;

pub use crate::oauth::tokens::{OAuthTokens, REFRESH_MARGIN, hidden_parts, with_hidden_parts};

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
    let blob = tokens
        .to_secret()
        .map_err(|_| LinkError::Failed("the sign-in could not be kept".into()))?;
    secrets.put(link, LinkSecret::OAuth, Some(&blob)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::block_on;
    use crate::link::fake_secrets::FakeLinkSecrets;
    use crate::secret_store::SecretText;
    use crate::time::Timestamp;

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
            resource: Some("https://mcp.example/mcp".into()),
            subject: None,
            client: None,
            client_auth: Default::default(),
        }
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
