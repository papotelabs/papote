//! The Mockups plugin's backend (wiki: Mockups plugin): a workspace's mockups, one file each under
//! `.papote/mockups/` (`.ui.json`, `.salt` or `.html`, the kind told by the extension); the tab's
//! handlers, the `mockup:` links, the Ctrl K provider and the agent's tools. A WebAssembly component
//! of the `papote:plugin@0.1.0` world (crates/papote-plugin-runner/wit/plugin.wit). Its one grant,
//! `files.write` on `${workspace}/.papote/mockups`, is pre-opened as `/workspace/.papote/mockups`.
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is compiled
//! for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod check;
pub mod names;
pub mod plugin;
pub mod store;
pub mod tools;

#[cfg(test)]
mod hostile_tests;
#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
papote_plugin_sdk::export_plugin!(plugin::Mockups => plugin::Mockups::new("/workspace"));
