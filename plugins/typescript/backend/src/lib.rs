//! The TypeScript plugin's backend, on the Rust plugin's model: typescript-language-server
//! started through the runner's `papote:plugin/process` and spoken to in LSP (`lsp.rs`,
//! `server.rs`), the agent's six tools (`tools.rs`), and Files' editor slots (`editor.rs`).
//!
//! The logic is in plain modules, tested natively against a fake server (`cargo test`); only
//! the entry below is compiled for the component. Never print to stdout: `eprintln!` is the log.

pub use papote_plugin_common::{host, lsp};

pub mod editor;
pub mod paths;
pub mod plugin;
pub mod server;
pub mod tools;

#[cfg(test)]
mod server_tests;
#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
mod component {
    use crate::host::{Host, Pipe};
    use crate::paths::{self, WORKSPACE};
    use papote_plugin_sdk::component::process;
    use papote_plugin_sdk::programs::{self, Request, RunError, RunOutput};

    /// How many folders `project_file` looks into at most, so a huge tree cannot hold a call.
    const MAX_FOLDERS: usize = 200;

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

        /// Breadth first, so a file near the top (`src/index.ts`) wins over a deep one.
        fn project_file(&self) -> Option<String> {
            let mut folders = std::collections::VecDeque::from([String::new()]);
            let mut seen = 0;
            while let Some(folder) = folders.pop_front() {
                seen += 1;
                if seen > MAX_FOLDERS {
                    return None;
                }
                if let Some(found) = scan_folder(&folder, &mut folders) {
                    return Some(found);
                }
            }
            None
        }
    }

    /// The first source file of `folder`, else its subfolders are queued for the search.
    fn scan_folder(folder: &str, queue: &mut std::collections::VecDeque<String>) -> Option<String> {
        for (name, is_dir) in sorted_entries(folder) {
            let path = if folder.is_empty() { name.clone() } else { format!("{folder}/{name}") };
            if is_dir {
                if !skipped_folder(&name) {
                    queue.push_back(path);
                }
            } else if paths::is_source(&path) && !name.ends_with(".d.ts") {
                return Some(path);
            }
        }
        None
    }

    /// Folders the project-file search never enters: dependencies, build output, hidden ones.
    fn skipped_folder(name: &str) -> bool {
        name == "node_modules" || name == "dist" || name == "target" || name.starts_with('.')
    }

    /// The entries of a workspace folder (empty for the root) as (name, is a folder), sorted; empty when unreadable.
    fn sorted_entries(folder: &str) -> Vec<(String, bool)> {
        let full = if folder.is_empty() { WORKSPACE.to_owned() } else { format!("{WORKSPACE}/{folder}") };
        let Ok(entries) = std::fs::read_dir(&full) else { return Vec::new() };
        let mut names: Vec<(String, bool)> =
            entries.filter_map(Result::ok).filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.file_type().ok()?.is_dir()))).collect();
        names.sort();
        names
    }

    papote_plugin_sdk::export_plugin!(crate::plugin::TypeScriptPlugin => crate::plugin::TypeScriptPlugin::new(Box::new(Runner)));
}
