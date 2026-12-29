//! The Anthropic plugin's backend: where the core's provider finds the API key (the core's
//! `anthropic.status`, `papote:plugin/anthropic`), the Anthropic API as a key in Papote's secret
//! store reaches it (the models list, whose answer says whether the key is accepted, and the rate
//! limits its headers report), and the API's part of `https://status.claude.com`, both over
//! `wasi:http`. A WebAssembly component of the `papote:plugin@0.1.0` world
//! (crates/papote-plugin-runner/wit/plugin.wit), built on `papote-plugin-sdk`.
//!
//! The key is sent as the reference `secret:anthropic/apiKey`, which the runner resolves in the
//! request's header: the component never holds it, and no handler can answer it. No file, no
//! program, no tool.
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is
//! compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod api;
pub mod plugin;
pub mod rate_limits;
pub mod service_status;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
mod component {
    use crate::plugin::{Anthropic, Host, Reply};
    use papote_plugin_sdk::component::anthropic;
    use papote_plugin_sdk::http::Get;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Imports;

    impl Host for Imports {
        fn key_status(&mut self, params: &str) -> Result<String, String> {
            anthropic::status(params)
        }

        fn get(
            &mut self,
            url: &str,
            headers: &[(&str, &str)],
            max: usize,
        ) -> Result<Reply, String> {
            let mut get = Get::new(url)
                .max_bytes(max)
                .total_timeout(crate::plugin::GET_TOTAL);
            for (name, value) in headers {
                get = get.header(name, value);
            }
            get.send().map(|r| Reply {
                status: r.status,
                headers: r
                    .headers
                    .into_iter()
                    .map(|(n, v)| (n, String::from_utf8_lossy(&v).into_owned()))
                    .collect(),
                body: r.body,
            })
        }

        fn now_ms(&mut self) -> u64 {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0)
        }
    }

    papote_plugin_sdk::export_plugin!(Anthropic => Anthropic::new(Box::new(Imports)));
}
