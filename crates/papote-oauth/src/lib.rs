//! OAuth 2.1 for Papote's sign-ins through the browser (wiki: External MCP servers › OAuth 2.1,
//! Network rules): Papote is a public client with PKCE, signing in with the authorization code
//! flow through the system browser and a one-shot loopback listener ([`listener`]).
//!
//! The parts, in the order of a sign-in: [`pkce`] and [`authorize`] the address the browser
//! opens and the checks of its callback, [`token`] the exchange and the refresh. Every address
//! the flow fetches goes through [`OAuthNet`] ([`net`]): `https`, public, no redirect, a reply
//! held to 64 KiB and a request to 10 s. [`pinned`] is the dial under it, which resolves a name
//! itself and connects only to an address judged; the MCP client dials its links with it too.
//!
//! What a sign-in leaves and the rules of its use are the core's ([`papote_core::oauth`]); how
//! the endpoints are found and the client id got (an MCP server's discovery and dynamic
//! registration), and where the tokens are kept, are the caller's.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod authorize;
pub mod listener;
#[cfg(test)]
mod listener_tests;
pub mod net;
pub mod pinned;
pub mod pkce;
pub mod token;
pub mod words;

pub use authorize::{
    AuthorizeParams, AuthorizeRequest, CALLBACK_MISMATCH, Endpoints, check_callback,
};
pub use listener::Loopback;
pub use net::OAuthNet;

use std::net::IpAddr;
use std::time::Duration;

/// Why a request of the flow, or a dial, failed. Its words are for the person; the server's
/// own words in it are already made safe ([`words::server_words`]) and hold no token, code or
/// verifier.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OAuthError {
    /// A failure already in words for the person.
    #[error("{0}")]
    Words(String),
    /// The token endpoint refused a refresh, or there is nothing to renew the token with: the
    /// person signs in again.
    #[error("{0}")]
    SignIn(String),
    /// No answer within the limit.
    #[error("did not answer in {} s", .0.as_secs())]
    Timeout(Duration),
    /// The network failed (no route, a reset, a certificate not valid), in its own words.
    #[error("cannot reach the server: {}", words::server_words(.0))]
    Network(String),
    /// A reply over the size limit, in bytes.
    #[error("the server's answer is over {0} bytes")]
    TooLarge(usize),
    /// The address rules refused the connection, in their words.
    #[error("{0}")]
    Refused(String),
    /// A name resolved only to an address of this computer or the person's network that the
    /// dial was not told it may reach: the person may confirm it.
    #[error("{words}")]
    LocalAddress {
        /// The address to confirm.
        address: IpAddr,
        /// The refusal, in words for the person.
        words: String,
    },
}
