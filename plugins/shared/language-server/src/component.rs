//! The runner as a `Host`: programs through `papote:process`, files through `wasi:filesystem` on
//! the workspace's pre-open. Compiled for the component only; each plugin's `lib.rs` exports its
//! plugin over a [`Runner`].

use std::path::Path;

use papote_plugin_common::host::{Host, Pipe};
use papote_plugin_common::paths::WORKSPACE;
use papote_plugin_sdk::component::process;
use papote_plugin_sdk::programs::{self, Request, RunError, RunOutput};

use crate::files;

/// The runner. `project_file` is the plugin's search for a file to open before a
/// workspace-wide symbol search, when its server needs one.
pub struct Runner {
    project_file: Option<fn() -> Option<String>>,
}

impl Runner {
    /// A runner whose server needs no file open to search the workspace.
    pub fn new() -> Self {
        Self { project_file: None }
    }

    /// A runner whose server searches the projects of the files it has open: `search` finds one.
    pub fn with_project_file(search: fn() -> Option<String>) -> Self {
        Self { project_file: Some(search) }
    }
}

impl Default for Runner {
    fn default() -> Self {
        Self::new()
    }
}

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
        files::read_text(Path::new(WORKSPACE), path)
    }

    fn exists(&self, path: &str) -> bool {
        files::is_file(Path::new(WORKSPACE), path)
    }

    fn env(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    fn project_file(&self) -> Option<String> {
        self.project_file.and_then(|search| search())
    }
}
