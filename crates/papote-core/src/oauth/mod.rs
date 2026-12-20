//! OAuth 2.1 sign-in, the parts that need no network and are shared by every feature that signs
//! the person in through the browser: an MCP link today ([`crate::link`]), connected accounts
//! next. [`tokens`] holds what a sign-in leaves and the rules of its use (when it is renewed,
//! which scopes the next sign-in asks for, which values are hidden from a server's words);
//! [`ports`] the one-shot loopback listener the browser comes back to.
//!
//! The HTTP of the flow (PKCE, the authorize address, the callback's checks, the token
//! requests) is the adapter crate `papote-oauth`'s; what is specific to a feature (an MCP
//! server's discovery and registration, where its tokens are kept) stays with that feature.

pub mod ports;
pub mod tokens;

pub use ports::{
    BoxedFuture, LoopbackListener, SignInCallback, SignInEnd, SignInRedirect, SignInSpawn,
};
pub use tokens::{
    ClientAuth, ClientRef, OAuthTokens, REFRESH_MARGIN, hidden_parts, with_hidden_parts,
};
