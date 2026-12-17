//! The OpenAI plugin's backend: the state of Papote's OpenAI provider (the runner's
//! `providers.status` import: see [`plugin::Host::provider_status`]), and the status of OpenAI's
//! services from `https://status.openai.com` over `wasi:http`, its one grant. A WebAssembly component of the
//! `papote:plugin@0.1.0` world (crates/papote-plugin-runner/wit/plugin.wit), built on
//! `papote-plugin-sdk`, which speaks the protocol and exports the component. No file, no program,
//! no secret, no tool.
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is
//! compiled for the component. Never print to stdout: `eprintln!` is the log.

pub mod plugin;
pub mod provider;
pub mod service_status;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
mod component {
    use crate::plugin::{Host, OpenAi};
    use papote_plugin_sdk::http::Get;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Imports;

    impl Host for Imports {
        fn provider_status(&mut self, params: &str) -> Result<String, String> {
            papote_plugin_sdk::component::providers::status(params)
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

    papote_plugin_sdk::export_plugin!(OpenAi => OpenAi::new(Box::new(Imports)));
}
