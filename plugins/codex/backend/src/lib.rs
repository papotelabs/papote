//! The Codex plugin's backend (README.md): the Codex CLI's version from `codex --version`, run
//! through `papote:process` (its one program), and the status of OpenAI's services from
//! `https://status.openai.com` over `wasi:http`. A WebAssembly component of the
//! `papote:plugin@0.1.0` world (crates/papote-plugin-runner/wit/plugin.wit), built on
//! `papote-plugin-sdk`. No file, no secret, no tool.
//!
//! The sign-in is not read: a program the runner starts gets an empty home of its own, so
//! `codex login status` would always answer "Not logged in", and `~/.codex/auth.json` holds the
//! tokens, which the plugin never reads. It waits for the core to lend its own check of `codex`
//! (as it lends `claude.status` to the Claude plugin).
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is
//! compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod cli;
pub mod plugin;
pub mod service_status;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
mod component {
    use crate::plugin::{Codex, Host};
    use papote_cli_provider_plugin::component::Network;
    use papote_plugin_sdk::programs::{self, ProgramState, Request, RunError, RunOutput};

    struct Imports;

    impl Host for Imports {
        fn program_state(&mut self, name: &str) -> ProgramState {
            programs::state(name)
        }

        fn run(&mut self, request: &Request) -> Result<RunOutput, RunError> {
            programs::run(request, None)
        }
    }

    papote_plugin_sdk::export_plugin!(Codex => Codex::new(Box::new(Imports), Box::new(Network)));
}
