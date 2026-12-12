//! The core's [`OAuthSignIn`] port over this crate (wiki: External MCP servers › OAuth 2.1):
//! the [`listener`](super::listener) the browser comes back to, and the client's
//! [`HttpMcpClient::fetch_challenge`], [`HttpMcpClient::begin_sign_in`] and
//! [`HttpMcpClient::finish_sign_in`]. The [`AuthorizeRequest`], with its PKCE verifier, stays
//! inside the session, in memory, for the one sign-in.

use super::authorize::AuthorizeRequest;
use super::challenge::ChallengeOutcome;
use super::listener::{SIGN_IN_WAIT, listen};
use crate::HttpMcpClient;
use async_trait::async_trait;
use papote_core::link::ports::{OAuthSignIn, SignInBegun, SignInRedirect, SignInSession};
use papote_core::link::{Link, LinkError};
use std::sync::Arc;
use std::time::Duration;

/// Signs links in through `client`, the client every saved link shares, so the tokens it
/// keeps are those its requests read.
pub struct HttpSignIn {
    client: Arc<HttpMcpClient>,
    wait: Duration,
}

impl HttpSignIn {
    /// Sign-ins through `client`, each waiting [`SIGN_IN_WAIT`] for the browser.
    pub fn new(client: Arc<HttpMcpClient>) -> Self {
        Self {
            client,
            wait: SIGN_IN_WAIT,
        }
    }
}

#[async_trait]
impl OAuthSignIn for HttpSignIn {
    async fn listen(&self) -> Result<SignInRedirect, LinkError> {
        listen(self.wait).await
    }

    async fn begin(&self, link: &Link, redirect_uri: &str) -> Result<SignInBegun, LinkError> {
        let challenge = match self.client.fetch_challenge(link).await? {
            ChallengeOutcome::NotNeeded => return Ok(SignInBegun::NotNeeded),
            ChallengeOutcome::SignIn(challenge) => challenge,
        };
        let request = self
            .client
            .begin_sign_in(link, &challenge, redirect_uri)
            .await?;
        Ok(SignInBegun::Open(Box::new(HttpSession {
            client: self.client.clone(),
            link: link.clone(),
            request,
        })))
    }
}

/// One sign-in begun, waiting for its callback.
struct HttpSession {
    client: Arc<HttpMcpClient>,
    link: Link,
    request: AuthorizeRequest,
}

#[async_trait]
impl SignInSession for HttpSession {
    fn address(&self) -> &str {
        self.request.url.as_str()
    }

    async fn finish(&self, query: &str) -> Result<(), LinkError> {
        self.client
            .finish_sign_in(&self.link, &self.request, query)
            .await
    }
}
