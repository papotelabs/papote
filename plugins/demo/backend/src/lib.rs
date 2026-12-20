//! The demo plugin's backend, a WebAssembly component of the `papote:plugin@0.1.0` world
//! (crates/papote-plugin-runner/wit/plugin.wit), built on `papote-plugin-sdk`: the SDK speaks
//! the protocol and exports the component, [`plugin::Demo`] holds the handlers and tools. The
//! plugin sends notifications through the SDK's `Outbox`. It runs in the sandbox: it reaches
//! only the folders it was granted, by their names inside the component (`/data`,
//! `/workspace`), with plain `std::fs`, and the runner reports each open and each refusal in the
//! workspace's Activity pane.
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is
//! compiled for the component. Never print to stdout: the runner sends it to stderr anyway, and
//! `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod dice;
pub mod faces;
pub mod journal;
pub mod log;
pub mod plugin;
pub mod probe;
pub mod todos;

#[cfg(test)]
mod testing;

#[cfg(target_arch = "wasm32")]
papote_plugin_sdk::export_plugin!(plugin::Demo => plugin::Demo::new(
    probe::Folders::component(),
    Box::new(papote_plugin_sdk::ids::random_u64),
    // The core's `slot.call`, for faces.rs.
    Box::new(|params| {
        let answer = papote_plugin_sdk::component::slots::call(&params.to_string())?;
        serde_json::from_str(&answer).map_err(|e| format!("slot.call answered no JSON: {e}"))
    }),
));
