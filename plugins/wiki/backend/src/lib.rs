//! The Wiki plugin's backend (wiki: Wiki plugin): a workspace's wiki, an index `wiki.json` and a
//! Markdown page for each, in `.papote/wiki` by default; the tab's handlers, the `wiki:` links,
//! the Ctrl K provider and the agent's four tools. A WebAssembly component of the `papote:plugin@0.1.0` world
//! (crates/papote-plugin-runner/wit/plugin.wit). Its one grant, `files.write` on
//! `${workspace}/.papote`, is pre-opened as `/workspace/.papote`.
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is compiled
//! for the component. Never print to stdout: `eprintln!` is the log.

pub mod doc;
pub mod fsio;
pub mod input;
pub mod layout;
pub mod links;
pub mod lock;
pub mod orphans;
pub mod plugin;
pub mod search;
pub mod store;
pub mod tools;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
papote_plugin_sdk::export_plugin!(plugin::Wiki => plugin::Wiki::new(
    "/workspace",
    Box::new(lock::SystemClock::default()),
    Box::new(papote_plugin_sdk::ids::new_uuid),
));
