//! The Dashboard plugin's backend (wiki: Dashboard plugin): the workspace's dashboards in
//! `.papote/dashboard/dashboards.json`, the tab's handlers, the todo operations, the `changed`
//! event, the Assistant's 13 tools and the Ctrl K provider. A WebAssembly component of the
//! `papote:plugin@0.1.0` world (crates/papote-plugin-runner/wit/plugin.wit), built on
//! `papote-plugin-sdk`, which speaks the protocol and exports the component. Its file grant,
//! `files.write` on `${workspace}/.papote/dashboard`, is pre-opened as
//! `/workspace/.papote/dashboard`; it reaches the core's `slot.list` through
//! `papote:plugin/slots`.`contributions` ([`host`]).
//!
//! Automated notes (wiki: Automated notes): with `capability:automation`, it lists the notes an
//! agent writes for the core, which runs them (`papote:plugin/automation`, [`automate`]), and
//! keeps each run's output in `local/` beside the file, ignored by git ([`outputs`]).
//!
//! Conversation panels: with `capability:conversations.read`, it passes the view's
//! `conversations.list` on to the core's `conversation.list` (`papote:plugin/conversation`,
//! [`conversations`]); the core tells the views `conversations.changed` itself.
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is
//! compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod args;
pub mod automate;
pub mod conversations;
pub mod layout;
pub mod model;
pub mod ops;
pub mod outputs;
pub mod plugin;
pub mod slot_list;
pub mod store;
pub mod switch;
pub mod tools;
pub mod words;

#[cfg(target_arch = "wasm32")]
mod host;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
papote_plugin_sdk::export_plugin!(plugin::Dashboard => plugin::Dashboard::new(
    store::Store::new("/workspace/.papote/dashboard"),
    Box::new(host::HostSlots),
)
.with_automations(Box::new(host::HostAutomations))
.with_conversations(Box::new(host::HostConversations)));
