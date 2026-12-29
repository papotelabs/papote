//! A sign-in, put together (wiki: External MCP servers › OAuth 2.1, the sequence diagram): a
//! request with no token for the server's challenge, then the address the browser opens, then
//! the callback's code exchanged and the tokens kept. The server's sign-in (the loopback
//! listener, the browser, cancel) calls these three in order and keeps the
//! [`AuthorizeRequest`] in memory between the second and the third.

use super::authorize::{AuthorizeRequest, check_callback};
use super::challenge::{ChallengeOutcome, SignInChallenge};
use super::discovery::{Discovered, discover};
use super::registration::client_id;
use super::{now, resource_of, token};
use crate::HttpMcpClient;
use crate::auth::Auth;
use crate::fault::Fault;
use crate::link_state::LinkState;
use papote_core::link::check::check_url;
use papote_core::link::oauth::{OAuthTokens, read_tokens, save_tokens};
use papote_core::link::record::LinkAuth;
use papote_core::link::{Link, LinkError};
use papote_core::secret_store::saved;

impl HttpMcpClient {
    /// Asks `link`'s server, with no token, whether it wants a sign-in: a probe (`server/discover`,
    /// else `initialize`, whose session is then ended) whose `401` (or `403` for scope) gives
    /// the challenge. The link's own address rules apply, its confirmed local address included.
    pub async fn fetch_challenge(&self, link: &Link) -> Result<ChallengeOutcome, LinkError> {
        check_url(&link.url, link.local_address).map_err(LinkError::Failed)?;
        let mut bare = link.clone();
        bare.auth = LinkAuth::None;
        bare.header_name = None;
        let auth = Auth::new(&bare, self.secrets.clone());
        let state = LinkState::new(&bare, self.limits, auth).map_err(Fault::into_link_error)?;
        match state.probe(&bare, false).await {
            Ok(_) => {
                let _ = state.end().await;
                Ok(ChallengeOutcome::NotNeeded)
            }
            Err(Fault::SignIn(_, challenge)) => Ok(ChallengeOutcome::SignIn(
                challenge.map(|c| *c).unwrap_or_default(),
            )),
            Err(fault) => Err(self.error(fault).await),
        }
    }

    /// The authorize request of a sign-in of `link` after `challenge`, back to `redirect_uri`
    /// (the server's loopback listener, `http://127.0.0.1:<port>/callback`): discovery, the
    /// client id (typed, else registered; else [`super::NEEDS_CLIENT_ID`]), PKCE and `state`.
    /// The scopes asked are the challenge's with those granted and wanted since the last
    /// sign-in, else the resource's `scopes_supported`, else none.
    pub async fn begin_sign_in(
        &self,
        link: &Link,
        challenge: &SignInChallenge,
        redirect_uri: &str,
    ) -> Result<AuthorizeRequest, LinkError> {
        let resource = resource_of(&link.url);
        let previous = read_tokens(self.secrets.as_ref(), &link.id)
            .await?
            .filter(|t| t.resource.as_deref() == Some(resource.as_str()));
        let begun = async {
            let found =
                discover(&self.oauth, &link.url, challenge.resource_metadata.as_ref()).await?;
            self.oauth.check(&found.server.authorization_endpoint)?;
            let client = client_id(&self.oauth, link, &found.server, redirect_uri).await?;
            let scopes = scopes_to_ask(challenge, previous.as_ref(), &found);
            let endpoints = found.server.endpoints();
            let request = AuthorizeRequest::new(
                &endpoints,
                client,
                redirect_uri.to_owned(),
                resource,
                scopes,
            )?;
            Ok::<_, Fault>(request)
        };
        match begun.await {
            Ok(request) => Ok(request),
            Err(fault) => Err(self.error(fault).await),
        }
    }

    /// Ends a sign-in begun by [`HttpMcpClient::begin_sign_in`] with `request`: the callback's
    /// `query` checked ([`check_callback`]), its code exchanged, the tokens kept in `link`'s
    /// secret (`secret:mcp/<id>.oauth`), replacing any before. Every error is in words for the
    /// person and holds nothing of the response or a token.
    pub async fn finish_sign_in(
        &self,
        link: &Link,
        request: &AuthorizeRequest,
        query: &str,
    ) -> Result<(), LinkError> {
        let code = check_callback(request, query)?;
        let tokens = match token::exchange(&self.oauth, request, &code, now()).await {
            Ok(tokens) => tokens,
            Err(error) => return Err(self.error(error.into()).await),
        };
        let kept = save_tokens(self.secrets.as_ref(), &link.id, &tokens).await;
        // Saved but not sure to survive a power cut: the link is signed in all the same (its
        // tokens are the ones the store holds), so the sign-in ends as a success; the doubt goes
        // to the log, in constant words: neither the link's id nor the error.
        if saved(kept)?.is_some() {
            eprintln!(
                "papote-mcp-client: a link was signed in and its tokens saved, but they may not \
                 survive a power cut: the secret store's folder could not be flushed to disk"
            );
        }
        Ok(())
    }
}

/// The scopes a sign-in asks for: the challenge's and the earlier sign-in's (granted and
/// wanted since), once each; else the resource's `scopes_supported`; else none.
fn scopes_to_ask(
    challenge: &SignInChallenge,
    previous: Option<&OAuthTokens>,
    found: &Discovered,
) -> Vec<String> {
    let mut scopes = challenge.scopes();
    for scope in previous.map(OAuthTokens::scopes_to_ask).unwrap_or_default() {
        if !scopes.contains(&scope) {
            scopes.push(scope);
        }
    }
    if scopes.is_empty() {
        scopes.clone_from(&found.resource.scopes_supported);
    }
    scopes
}
