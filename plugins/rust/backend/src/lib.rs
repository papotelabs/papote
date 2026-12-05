//! The Rust plugin's backend (wiki: Rust plugin), slice R1: rust-analyzer started through the
//! runner's `papote:plugin/process` and spoken to in LSP (`lsp.rs`, `server.rs`), the agent's
//! six tools (`tools.rs`), and Files' editor slots (`editor.rs`).
//!
//! The logic is in plain modules, tested natively against a fake server (`cargo test`); only
//! the entry below is compiled for the component. Never print to stdout: `eprintln!` is the log.

pub use papote_plugin_common::{host, lsp};

pub mod cargo;
pub mod editor;
pub mod paths;
pub mod plugin;
pub mod server;
pub mod tools;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod cargo_tests;

#[cfg(target_arch = "wasm32")]
mod component {
    use crate::host::{Host, Pipe};
    use crate::paths::WORKSPACE;
    use papote_plugin_sdk::component::process;
    use papote_plugin_sdk::programs::{self, Request, RunError, RunOutput};

    /// The runner: programs through `papote:process`, files through `wasi:filesystem` on the
    /// workspace's pre-open.
    struct Runner;

    struct Child(process::Child);

    impl Pipe for Child {
        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            self.0.write_stdin(bytes)
        }

        fn read(&mut self, max: u32, wait_ms: u32) -> Option<Vec<u8>> {
            self.0.read_stdout(max, wait_ms)
        }

        fn drain_stderr(&mut self) -> Vec<u8> {
            let mut kept = Vec::new();
            while let Some(bytes) = self.0.read_stderr(1 << 20, 0) {
                if bytes.is_empty() {
                    break;
                }
                kept.extend_from_slice(&bytes);
            }
            kept
        }

        fn ended(&mut self) -> bool {
            self.0.status().is_some()
        }

        fn kill(&mut self) {
            let _ = self.0.kill();
        }
    }

    impl Host for Runner {
        fn run(&mut self, request: &Request) -> Result<RunOutput, RunError> {
            programs::run(request, None)
        }

        fn spawn(&mut self, request: &Request) -> Result<Box<dyn Pipe>, RunError> {
            let child = process::spawn(&request.into()).map_err(RunError::from)?;
            Ok(Box::new(Child(child)))
        }

        fn read(&self, path: &str) -> Result<String, String> {
            std::fs::read_to_string(format!("{WORKSPACE}/{path}")).map_err(|error| format!("cannot read {path}: {error}"))
        }

        fn exists(&self, path: &str) -> bool {
            std::path::Path::new(&format!("{WORKSPACE}/{path}")).is_file()
        }

        fn env(&self, name: &str) -> Option<String> {
            std::env::var(name).ok()
        }
    }

    papote_plugin_sdk::export_plugin!(crate::plugin::RustPlugin => crate::plugin::RustPlugin::new(Box::new(Runner)));
}
