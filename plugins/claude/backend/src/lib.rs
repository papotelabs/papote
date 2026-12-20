//! The Claude plugin's backend (wiki: Claude plugin): the Claude Code line and the plan quota from
//! the core's `claude.status` (`papote:plugin/claude`), and the status of Claude's services from
//! `https://status.claude.com` over `wasi:http`, its one grant. A WebAssembly component of the
//! `papote:plugin@0.1.0` world (crates/papote-plugin-runner/wit/plugin.wit), built on
//! `papote-plugin-sdk`, which speaks the protocol and exports the component. No file, no program,
//! no secret, no tool.
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is
//! compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod plugin;
pub mod service_status;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
mod component {
    use crate::plugin::{Claude, Host};
    use papote_plugin_sdk::component::claude;
    use papote_plugin_sdk::http::Get;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Imports;

    impl Host for Imports {
        fn claude_status(&mut self, params: &str) -> Result<String, String> {
            claude::status(params)
        }

        fn get(&mut self, url: &str, max: usize) -> Result<(u16, Vec<u8>), String> {
            Get::new(url)
                .header("accept", "application/json")
                .max_bytes(max)
                .total_timeout(crate::plugin::GET_TOTAL)
                .send()
                .map(|r| (r.status, r.body))
        }

        fn now_ms(&mut self) -> u64 {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0)
        }
    }

    papote_plugin_sdk::export_plugin!(Claude => Claude::new(Box::new(Imports)));
}
