//! The MCP client of Papote's links (wiki: External MCP servers › The transport, Network
//! rules): [`HttpMcpClient`] implements the core's [`McpClient`] port over Streamable HTTP. It
//! is the only crate that talks to an outside MCP server.
//!
//! Every request first judges the link's address ([`check_url`]); every connection resolves
//! the name itself and connects only to an address judged ([`pinned`]); no redirect is
//! followed; bodies, events and waits are held to [`Limits`].
//!
//! The parts, from the wire up: [`sse`] reads event streams, [`transport`] POSTs one message
//! and reads its answer, [`legacy`] keeps a handshake-era session, [`modern`] sends the
//! stateless era's requests, [`era`] finds which of the two a server speaks, and [`link_state`]
//! chooses the era for each request. One [`link_state::LinkState`] per link lives as long as
//! its address does.
//!
//! A link's bearer token or custom header is read from the secret store, through the core's
//! [`LinkSecrets`] port, at each request and sent only to the link's own URL ([`auth`]); the
//! server's words in an error, and its result's text, are cleaned of every stored secret, and
//! its words of any `Authorization` value ([`fault`]).
//!
//! An OAuth link's access token is read the same way, renewed on the way when it is about to
//! expire or after a `401` ([`oauth`]); the sign-in itself is [`HttpMcpClient::fetch_challenge`],
//! [`HttpMcpClient::begin_sign_in`] and [`HttpMcpClient::finish_sign_in`], served to the core's
//! sign-in port, with the loopback listener the browser comes back to, by [`oauth::HttpSignIn`].

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod auth;
mod conn;
mod era;
mod fault;
mod legacy;
mod limits;
mod link_state;
mod modern;
pub mod oauth;
mod pinned;
mod rpc;
mod sse;
mod transport;

#[cfg(test)]
mod tests;

pub use limits::Limits;

use async_trait::async_trait;
use link_state::LinkState;
use oauth::OAuthNet;
use oauth::renew::Renewal;
use papote_core::link::check::check_url;
use papote_core::link::oauth::with_hidden_parts;
use papote_core::link::ports::Probe;
use papote_core::link::{Link, LinkError, LinkId, LinkSecrets, McpClient, ServerNews};
use papote_core::secret_store::SecretText;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// The client of every link: one connection per link, made on its first request and replaced
/// when the link's address, confirmed local address or authentication changes. Credentials
/// are read from its [`LinkSecrets`] at each request, never kept.
pub struct HttpMcpClient {
    limits: Limits,
    secrets: Arc<dyn LinkSecrets>,
    links: Mutex<HashMap<LinkId, Arc<LinkState>>>,
    /// The way to the OAuth flow's addresses.
    oauth: OAuthNet,
    /// Each OAuth link's turn to renew its token, shared by its successive connections.
    renewals: Mutex<HashMap<LinkId, Arc<tokio::sync::Mutex<()>>>>,
}

impl HttpMcpClient {
    /// A client held to the spec's limits, reading the links' credentials from `secrets`.
    pub fn new(secrets: Arc<dyn LinkSecrets>) -> Self {
        Self::with_limits(Limits::default(), secrets)
    }

    /// A client held to `limits` (tests shorten the times).
    pub fn with_limits(limits: Limits, secrets: Arc<dyn LinkSecrets>) -> Self {
        Self {
            limits,
            secrets,
            links: Mutex::default(),
            oauth: OAuthNet::new(),
            renewals: Mutex::default(),
        }
    }

    /// The client of the tests, whose OAuth flow reaches their fake servers on `127.0.0.1`.
    #[cfg(test)]
    pub(crate) fn for_oauth_tests(limits: Limits, secrets: Arc<dyn LinkSecrets>) -> Self {
        Self {
            oauth: OAuthNet::for_tests(),
            ..Self::with_limits(limits, secrets)
        }
    }

    /// Every stored value a server's words are cleaned of, the tokens inside an OAuth blob
    /// included.
    async fn hidden(&self) -> Vec<SecretText> {
        with_hidden_parts(self.secrets.values_to_hide().await)
    }

    /// `fault` as the port answers it, cleaned of every stored secret.
    async fn error(&self, fault: fault::Fault) -> LinkError {
        let error = fault.into_link_error();
        match error {
            LinkError::Failed(_) | LinkError::NeedsSignIn(_) => {
                fault::hide_in_error(error, &self.hidden().await)
            }
            other => other,
        }
    }

    fn links(&self) -> MutexGuard<'_, HashMap<LinkId, Arc<LinkState>>> {
        lock(&self.links)
    }

    /// `link`'s connection, once its address passed the rules.
    fn state(&self, link: &Link) -> Result<Arc<LinkState>, LinkError> {
        check_url(&link.url, link.local_address).map_err(LinkError::Failed)?;
        let mut links = self.links();
        if let Some(state) = links.get(&link.id).filter(|s| s.serves(link)) {
            return Ok(state.clone());
        }
        let turn = lock(&self.renewals)
            .entry(link.id.clone())
            .or_default()
            .clone();
        let renewal = Renewal::new(self.oauth.clone(), turn);
        let auth = auth::Auth::with_renewal(link, self.secrets.clone(), renewal);
        let state = LinkState::new(link, self.limits, auth);
        let state = Arc::new(state.map_err(|f| f.into_link_error())?);
        links.insert(link.id.clone(), state.clone());
        Ok(state)
    }
}

/// A map of the client's, still usable after a panic while it was held (plain data).
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

#[async_trait]
impl McpClient for HttpMcpClient {
    async fn probe(&self, link: &Link) -> Result<Probe, LinkError> {
        let state = self.state(link)?;
        match state.probe(link, false).await {
            Ok(probe) => Ok(probe),
            Err(fault) => Err(self.error(fault).await),
        }
    }

    async fn list_tools(&self, link: &Link, cursor: Option<&str>) -> Result<Value, LinkError> {
        let state = self.state(link)?;
        match state.list_tools(link, cursor).await {
            Ok(page) => Ok(page),
            Err(fault) => Err(self.error(fault).await),
        }
    }

    async fn call_tool(
        &self,
        link: &Link,
        tool: &str,
        input: &Value,
        timeout: Duration,
    ) -> Result<Value, LinkError> {
        let state = self.state(link)?;
        match state.call_tool(link, tool, input, timeout).await {
            Ok(mut result) => {
                auth::hide_in_result(&mut result, &self.hidden().await);
                Ok(result)
            }
            Err(fault) => Err(self.error(fault).await),
        }
    }

    fn take_news(&self, link: &LinkId) -> ServerNews {
        let state = self.links().get(link).cloned();
        state.map(|s| s.conn().take_news()).unwrap_or_default()
    }

    /// Sends the legacy era's `DELETE` when a session is open, and forgets the connection.
    async fn end_session(&self, link: &LinkId) -> Result<(), LinkError> {
        let state = self.links().remove(link);
        match state {
            Some(state) => match state.end().await {
                Ok(()) => Ok(()),
                Err(fault) => Err(self.error(fault).await),
            },
            None => Ok(()),
        }
    }
}
