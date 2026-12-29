//! What plugin backends that drive a language server over LSP share, so the Rust and the
//! TypeScript plugins (and the next one) write only what is theirs:
//!
//! - [`lsp`]: the base protocol's framing.
//! - [`host`]: the runner as traits ([`host::Host`], [`host::Pipe`]), so the logic runs natively
//!   in tests against a fake server.
//! - [`paths`]: the workspace's paths, URIs and places, and UTF-16 columns.
//! - [`server`]: [`server::Server`], the small trait a plugin implements to say how its server
//!   differs: its name, how it starts, its configuration, its files and diagnostic codes.
//! - [`session`]: [`session::Session`], the client's side of LSP with one started server.
//! - [`tools`]: the agent's six tools, over a session.
//! - [`editor`]: Files' editor slots, over a session.
//! - [`backend`]: [`backend::Backend`], the server started on demand, with the timer, the
//!   tools and the handlers a plugin forwards to.
//!
//! Plain Rust over `papote-plugin-sdk`: it does no I/O of its own, so it builds natively (tests)
//! and for `wasm32-wasip2` (the plugin's component) alike. Never print to stdout from here:
//! `eprintln!` is the component's log.

#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod backend;
pub mod editor;
pub mod host;
pub mod lsp;
pub mod paths;
pub mod server;
pub mod session;
pub mod tools;

#[cfg(test)]
mod tests;
