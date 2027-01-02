//! The Ollama plugin's backend: the local Ollama server's state (its version, its models, the
//! models loaded now, read from `http://127.0.0.1:11434`), and the tab's actions on it: start and
//! stop `ollama serve`, search ollama.com's catalogue, read a tag's size from registry.ollama.ai,
//! download, update and delete a model, load and unload one. The program runs through the core's
//! runs (`run.*`, `capability:run`), as the person; the HTTP goes over `wasi:http` to the three
//! origins the grant names. A WebAssembly component of the `papote:plugin@0.1.0` world
//! (crates/papote-plugin-runner/wit/plugin.wit), built on `papote-plugin-sdk`. No secret, no tool.
//!
//! The logic is in plain modules behind [`host::Host`], tested natively (`cargo test`); only the
//! entry below is compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod api;
pub mod catalogue;
pub mod download;
pub mod follow;
pub mod format;
pub mod handlers;
pub mod host;
pub mod loads;
pub mod names;
pub mod plugin;
pub mod pull_log;
pub mod registry;
pub mod runs;
pub mod text;

#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_actions;
#[cfg(test)]
mod tests_download;
#[cfg(test)]
mod tests_load;
#[cfg(test)]
mod tests_parse;

#[cfg(target_arch = "wasm32")]
mod component {
    use crate::host::{Answer, Host};
    use crate::plugin::Ollama;
    use papote_plugin_sdk::http::{Get, Post};
    use papote_plugin_support::core_request::{Core, ask};
    use papote_plugin_support::stored_file::{self, Content};
    use serde_json::Value;
    use std::path::Path;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    /// How long connecting may take: Ollama is on this machine; ollama.com and the registry get
    /// the same, each request's total bounding the rest.
    const CONNECT: Duration = Duration::from_secs(3);
    /// The most of Ollama's answer to a POST read.
    const MAX_POST: usize = 1024 * 1024;
    /// The plugin's data folder, as the runner pre-opens it.
    const DATA: &str = "/data";

    struct Imports;

    impl Core for Imports {
        fn request(&mut self, method: &str, params: &str) -> Result<String, String> {
            papote_plugin_sdk::component::run::request(method, params)
        }
    }

    impl Host for Imports {
        fn get(&mut self, url: &str, accept: &str, max: usize, total: Duration) -> Answer {
            Get::new(url)
                .header("accept", accept)
                .max_bytes(max)
                .timeout(CONNECT.min(total))
                .total_timeout(total)
                .send()
                .map(|r| (r.status, r.body))
        }

        fn post(&mut self, url: &str, body: &Value, total: Duration) -> Answer {
            Post::new(url)
                .json(body)
                .max_bytes(MAX_POST)
                .timeout(total)
                .total_timeout(total)
                .send()
                .map(|r| (r.status, r.body))
        }

        fn run(&mut self, method: &str, params: &Value) -> Result<Value, String> {
            ask(self, method, params)
        }

        fn now_ms(&mut self) -> u64 {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64)
        }

        fn read_file(&mut self, name: &str) -> Result<Option<String>, String> {
            match stored_file::read_text(&Path::new(DATA).join(name), name)? {
                Content::Missing => Ok(None),
                Content::Text { text, .. } => Ok(Some(text)),
                Content::Unreadable { reason, .. } => Err(reason),
            }
        }

        fn write_file(&mut self, name: &str, text: Option<&str>) -> Result<(), String> {
            match text {
                Some(text) => {
                    stored_file::replace(Path::new(DATA), name, text).map_err(|e| e.to_string())
                }
                None => match std::fs::remove_file(Path::new(DATA).join(name)) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                    _ => Ok(()),
                },
            }
        }
    }

    papote_plugin_sdk::export_plugin!(Ollama => Ollama::new(Box::new(Imports)));
}
