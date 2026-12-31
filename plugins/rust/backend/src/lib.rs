//! The Rust plugin's backend (wiki: Rust plugin): rust-analyzer started through the runner's
//! `papote:plugin/process` and spoken to in LSP (`server.rs`, after `trust.rs` read what the
//! repository would make it run), the agent's six rust-analyzer tools (`tools.rs`), cargo's
//! `build` and `test` (`cargo.rs`, `cargo_answers.rs`), Files' editor slots, and the Dashboard's
//! Diagnostics panel's handlers, answered from what the shared `watch` saw of the server. The
//! session, the tools and the editor's handlers are `papote-plugin-common`'s; the server's life,
//! what the panel sees of it and the component's entry are shared with the TypeScript plugin
//! (`plugins/shared/language-server`).
//!
//! The logic is in plain modules, tested natively against a fake server (`cargo test`); only
//! the entry below is compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod cargo;
pub mod cargo_answers;
pub mod linker;
pub mod paths;
pub mod plugin;
pub mod program_env;
pub mod reload;
pub mod server;
pub mod tools;
pub mod trust;

#[cfg(test)]
mod cargo_tests;
#[cfg(test)]
mod linker_tests;
#[cfg(test)]
mod reload_editor_tests;
#[cfg(test)]
mod reload_fake;
#[cfg(test)]
mod reload_lend_tests;
#[cfg(test)]
mod reload_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod trust_tests;
#[cfg(test)]
mod watch_tests;

#[cfg(target_arch = "wasm32")]
papote_plugin_sdk::export_plugin!(crate::plugin::RustPlugin => crate::plugin::RustPlugin::new(Box::new(papote_language_server_plugin::component::Runner::new())));
