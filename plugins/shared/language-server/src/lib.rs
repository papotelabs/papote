//! What the plugins that drive a language server (Rust, TypeScript) share on top of
//! `papote-plugin-common`:
//!
//! - [`driver::Driver`]: the common crate's `Backend`, plus a server stopped when the plugin has
//!   not been used for a while (the host's idle stop never comes while it runs) or when a
//!   setting it was started with changes, starts bounded by the call's own limit, and a capped
//!   `diagnostics` answer.
//! - [`launch::launch`]: a server started from a request the plugin builds (its program, its
//!   arguments, its folder, its variables) and initialised within the call's limit.
//! - [`files`]: the workspace's files read with a size bound.
//! - [`watch`]: what the Dashboard's Diagnostics panel shows of the server, read as its messages
//!   pass, without starting it or asking it anything; [`watching::Watching`], the driver with
//!   the panel's handlers and events on top.
//! - `component` (WebAssembly only): the runner as a `Host`.
//! - `testing` (feature `testing`): the fake server and workspace the plugins' tests use.
//!
//! Plain Rust over the SDK, like the common crate: no I/O of its own but the workspace's files.
//! Never print to stdout from here: `eprintln!` is the component's log.

#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

// What `forward_to_driver!` names, so the plugin that uses it needs no dependency of its own for it.
#[doc(hidden)]
pub use papote_plugin_sdk as __sdk;
#[doc(hidden)]
pub use serde_json as __serde_json;

#[macro_use]
mod forward;

pub mod budget;
pub mod driver;
pub mod files;
pub mod launch;
pub mod switch;
pub mod watch;
pub mod watching;

#[cfg(target_arch = "wasm32")]
pub mod component;

#[cfg(any(test, feature = "testing"))]
#[allow(clippy::expect_used, clippy::unwrap_used, missing_docs)]
pub mod testing;

#[cfg(test)]
mod tests;
