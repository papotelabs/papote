//! The Wiki plugin's backend (wiki: Wiki plugin): a workspace's wiki, an index `wiki.json` and a
//! Markdown page for each, in `.papote/wiki` by default; the tab's handlers, the `wiki:` links,
//! the Ctrl K provider and the agent's four tools. A WebAssembly component of the `papote:plugin@0.1.0` world
//! (crates/papote-plugin-runner/wit/plugin.wit). Its one grant, `files.write` on
//! `${workspace}/.papote`, is pre-opened as `/workspace/.papote`.
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is compiled
//! for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

// Only the entry is public: the rest is the plugin's own, reached by its tests inside the crate.
mod doc;
mod fsio;
mod input;
mod layout;
mod links;
mod listing;
mod lock;
mod orphans;
pub mod plugin;
mod relink;
mod search;
mod store;
mod tools;
mod working;
mod write;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
papote_plugin_sdk::export_plugin!(plugin::Wiki => plugin::Wiki::new(
    "/workspace",
    Box::new(lock::SystemClock::default()),
    Box::new(papote_plugin_sdk::ids::new_uuid),
));
