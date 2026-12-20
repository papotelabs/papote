//! The Gemini plugin's backend (README.md): the Gemini CLI's version, from `gemini --version` run
//! through `papote:process` (its one program); how the CLI is signed in, from the files of its
//! own folder `~/.gemini` (read-only, `/roots/.gemini` in the component); and the open incidents
//! of Google's Gemini services from `https://status.cloud.google.com` over `wasi:http`. A
//! WebAssembly component of the `papote:plugin@0.1.0` world
//! (crates/papote-plugin-runner/wit/plugin.wit), built on `papote-plugin-sdk`. No secret, no tool.
//!
//! The component sees no environment variable of the person's (only `PAPOTE_PLUGIN` and
//! `PAPOTE_WORKSPACE`), so a key set there is not seen: only `~/.gemini/.env` is read, and only
//! the names it sets leave this crate, never a value.
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is
//! compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod auth;
pub mod cli;
pub mod folder;
pub mod jsonc;
pub mod plugin;
pub mod service_status;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
mod component {
    use crate::folder::Folder;
    use crate::plugin::{CONFIG_DIR, Gemini, Host};
    use papote_plugin_sdk::http::Get;
    use papote_plugin_sdk::programs::{self, Request, RunError, RunOutput};
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Imports {
        config: Folder,
    }

    impl Host for Imports {
        fn run(&mut self, request: &Request) -> Result<RunOutput, RunError> {
            programs::run(request, None)
        }

        fn read(&mut self, name: &str, max: u64) -> Result<Option<Vec<u8>>, String> {
            self.config.read(name, max)
        }

        fn is_file(&mut self, name: &str) -> Result<bool, String> {
            self.config.is_file(name)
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

    papote_plugin_sdk::export_plugin!(Gemini => Gemini::new(Box::new(Imports {
        config: Folder::new(CONFIG_DIR),
    })));
}
