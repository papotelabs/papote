//! The TypeScript plugin's backend, on the Rust plugin's model: typescript-language-server run by
//! `node` through the runner's `papote:plugin/process` and spoken to in LSP (`server.rs`), the
//! agent's six tools (`tools.rs`), Files' editor slots, and the Dashboard's Diagnostics panel's
//! handlers, answered from what the shared `watch` saw of the server. The session, the tools and
//! the editor's handlers are `papote-plugin-common`'s; the server's life, what the panel sees of
//! it and the component's entry are shared with the Rust plugin (`plugins/shared/language-server`).
//!
//! The logic is in plain modules, tested natively against a fake server (`cargo test`); only
//! the entry below is compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod paths;
pub mod plugin;
pub mod project;
pub mod server;
pub mod tools;

#[cfg(test)]
mod server_tests;
#[cfg(all(test, windows))]
mod spawn_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod watch_tests;

#[cfg(target_arch = "wasm32")]
mod component {
    use papote_language_server_plugin::component::Runner;

    /// tsserver searches the projects of the files it has open: the workspace's first one.
    fn project_file() -> Option<String> {
        crate::project::project_file(std::path::Path::new(papote_plugin_common::paths::WORKSPACE))
    }

    papote_plugin_sdk::export_plugin!(crate::plugin::TypeScriptPlugin => crate::plugin::TypeScriptPlugin::new(Box::new(Runner::with_project_file(project_file))));
}
