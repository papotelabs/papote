//! The Mistral plugin's backend: what Papote's Mistral provider knows (its state, where its API
//! key was found, its models and tiers), from the core's `provider.status`
//! (`papote:plugin/provider`), passed on to the views. A WebAssembly component of the
//! `papote:plugin@0.1.0` world (crates/papote-plugin-runner/wit/plugin.wit), built on
//! `papote-plugin-sdk`, which speaks the protocol and exports the component. No file, no program,
//! no network, no tool. The plugin declares the secret `apiKey` so the person can type the key in
//! its settings; the provider reads it, the plugin never does.
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is
//! compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod plugin;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
mod component {
    use crate::plugin::Mistral;
    use papote_keyed_provider_plugin::component::Imports;

    papote_plugin_sdk::export_plugin!(Mistral => Mistral::new(Box::new(Imports)));
}
