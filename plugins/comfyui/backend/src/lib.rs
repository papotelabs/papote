//! The ComfyUI plugin's backend. It gives text-only models four tools (`generate`,
//! `list_workflows`, `status`, `cancel`) that drive a local ComfyUI over its HTTP API at
//! `http://127.0.0.1:8188`, its one network grant; starts and stops ComfyUI through the core's
//! runs (`capability:run`); and serves the tab, the image card and the Agent workflows screen.
//! ComfyUI's own interface is not redrawn: the tab frames it.
//!
//! A WebAssembly component of the `papote:plugin@0.1.0` world
//! (crates/papote-plugin-runner/wit/plugin.wit), built on `papote-plugin-sdk`. The logic is in
//! plain modules behind [`host::Host`], tested natively (`cargo test`); only the entry below is
//! compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod api;
pub mod comfy;
pub mod generate;
pub mod handlers;
pub mod host;
pub mod import;
pub mod jobs;
pub mod plugin;
pub mod store;
pub mod tools;
pub mod words;
pub mod workflow;
pub mod workflow_handlers;

#[cfg(test)]
mod testing;

#[cfg(target_arch = "wasm32")]
mod component {
    use crate::host::Host;
    use crate::plugin::ComfyUi;
    use papote_plugin_sdk::http::{Get, Post};
    use papote_plugin_support::core_request::{Core, ask};
    use papote_plugin_support::stored_file::{self, Content};
    use serde_json::Value;
    use std::path::Path;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    /// How long connecting to ComfyUI may take: it is on this machine.
    const CONNECT: Duration = Duration::from_secs(2);
    /// The plugin's data folder, as the runner pre-opens it.
    const DATA: &str = "/data";

    struct Imports;

    impl Core for Imports {
        fn request(&mut self, method: &str, params: &str) -> Result<String, String> {
            papote_plugin_sdk::component::run::request(method, params)
        }
    }

    impl Host for Imports {
        fn get(&mut self, url: &str, max: usize, total: Duration) -> Result<(u16, Vec<u8>), String> {
            Get::new(url).max_bytes(max).timeout(CONNECT).total_timeout(total).send().map(|r| (r.status, r.body))
        }

        fn post(&mut self, url: &str, body: &Value, total: Duration) -> Result<(u16, Vec<u8>), String> {
            Post::new(url).json(body).max_bytes(crate::api::MAX_BODY).timeout(CONNECT).total_timeout(total).send().map(|r| (r.status, r.body))
        }

        fn run(&mut self, method: &str, params: &Value) -> Result<Value, String> {
            ask(self, method, params)
        }

        fn now_ms(&mut self) -> u64 {
            SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
        }

        fn sleep_ms(&mut self, ms: u64) {
            std::thread::sleep(Duration::from_millis(ms));
        }

        fn random(&mut self) -> u64 {
            papote_plugin_sdk::ids::random_u64()
        }

        fn read_file(&mut self, name: &str) -> Result<Option<String>, String> {
            match stored_file::read_text(&Path::new(DATA).join(name), name)? {
                Content::Missing => Ok(None),
                Content::Text { text, .. } => Ok(Some(text)),
                Content::Unreadable { reason, .. } => Err(reason),
            }
        }

        fn write_file(&mut self, name: &str, text: &str) -> Result<(), String> {
            stored_file::replace(Path::new(DATA), name, text).map_err(|e| e.to_string())
        }
    }

    papote_plugin_sdk::export_plugin!(ComfyUi => ComfyUi::new(Box::new(Imports)));
}
