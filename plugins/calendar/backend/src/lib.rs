//! The Calendar plugin's backend: the workspace's events in `.papote/calendar/events.json`, the
//! views' handlers and the Assistant's tools. A WebAssembly component of the `papote:plugin@0.1.0`
//! world (crates/papote-plugin-runner/wit/plugin.wit), built on `papote-plugin-sdk`, which speaks
//! the protocol and exports the component. Its one file grant, `files.write` on
//! `${workspace}/.papote/calendar`, is pre-opened as `/workspace/.papote/calendar`.
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is
//! compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod book;
pub mod event;
pub mod plugin;
pub mod repeat;
pub mod store;

#[cfg(target_arch = "wasm32")]
papote_plugin_sdk::export_plugin!(plugin::Calendar => plugin::Calendar::new(
    store::Store::new("/workspace/.papote/calendar"),
    Box::new(|| papote_plugin_sdk::ids::new_id("ev")),
));
