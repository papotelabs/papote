//! OAuth 2.1 for a link (wiki: External MCP servers › OAuth 2.1, Network rules): Papote is a
//! public client with PKCE, signing in with the authorization code flow through the system
//! browser and a one-shot loopback listener ([`listener`]); the orchestration (one sign-in
//! per link, cancel, the status words) is the core's `SignInDesk`, over [`HttpSignIn`].
//!
//! The flow shared with every OAuth sign-in is `papote-oauth`'s, re-exported here: [`pkce`] and
//! [`authorize`] the address the browser opens and the checks of its callback, [`token`] the
//! exchange and the refresh, [`listener`] the loopback listener. What is an MCP server's stays
//! here: [`challenge`] reads the server's `401` ([`crate::HttpMcpClient::fetch_challenge`]),
//! [`discovery`] its metadata and its authorization server's, [`registration`] the client id;
//! [`crate::HttpMcpClient::begin_sign_in`] and [`crate::HttpMcpClient::finish_sign_in`] put
//! them together and keep the tokens under `secret:mcp/<id>.oauth`. `renew` renews a link's
//! token on the way of its requests ([`crate::auth`]). Every address the flow fetches goes
//! through [`OAuthNet`]: `https`, public, no redirect, never the link's local-address
//! confirmation.

pub mod challenge;
pub mod discovery;
mod flow;
pub mod registration;
pub(crate) mod renew;
mod sign_in;

pub use papote_oauth::{authorize, listener, pkce, token};

pub use authorize::{AuthorizeRequest, CALLBACK_MISMATCH, check_callback};
pub use challenge::{ChallengeOutcome, SignInChallenge, parse_challenge};
pub use discovery::{AuthServerMetadata, Discovered, ResourceMetadata};
pub(crate) use papote_oauth::OAuthNet;
pub use registration::NEEDS_CLIENT_ID;
pub use sign_in::HttpSignIn;

use papote_core::time::Timestamp;
use std::time::{SystemTime, UNIX_EPOCH};

/// Now, as the tokens' expiry is written. The client is an adapter and reads the OS clock.
pub(crate) fn now() -> Timestamp {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    Timestamp(i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

/// The `resource` of a link at `url`: its address without a trailing slash.
pub fn resource_of(url: &str) -> String {
    url.trim_end_matches('/').to_owned()
}
