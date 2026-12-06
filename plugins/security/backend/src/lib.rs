//! The Security plugin's backend (wiki: Security plugin), slice S1: the built-in checks
//! (`leaks.rs`: credential files, token-shaped lines committed, staged or on disk, literals in
//! build and CI files, remotes with a password, `credential.helper store`), the allowlists
//! (`allowlist.rs`) and the agent's four tools (`tools.rs`), answered by running `git` through the
//! runner's `papote:plugin/process` in the workspace folder (`/workspace`).
//!
//! The logic is in plain modules, tested natively against real temporary repositories
//! (`cargo test`, git on PATH); only the entry below is compiled for the component. Never print to
//! stdout: `eprintln!` is the log.

pub mod allowlist;
pub mod container;
pub mod git;
pub mod hardening;
pub mod history;
pub mod host;
pub mod jobs;
pub mod leaks;
pub mod literals;
pub mod parsers;
pub mod paths;
pub mod plugin;
pub mod report;
pub mod scanner;
pub mod setup;
pub mod shapes;
pub mod tools;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
mod component {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use crate::host::{Ended, Host, Run, RunError, RunOutput, Spawn};
    use papote_plugin_sdk::component::{process, slots};
    use papote_plugin_sdk::programs::{self, Request};

    /// A scanner's output kept at most, of each stream: past it, what follows is dropped.
    const MAX_OUTPUT: usize = 64 * 1024 * 1024;

    /// `git` through the runner, files through `wasi:filesystem` on the pre-open, scanners as the
    /// runner's children, drained on each poll.
    #[derive(Default)]
    struct Runner {
        next: u64,
        children: HashMap<u64, (process::Child, Vec<u8>, Vec<u8>)>,
    }

    /// Reads what a stream has now, without waiting, onto `kept`.
    fn drain(read: impl Fn(u32, u32) -> Option<Vec<u8>>, kept: &mut Vec<u8>) {
        while let Some(bytes) = read(1024 * 1024, 0) {
            if bytes.is_empty() {
                break;
            }
            let room = MAX_OUTPUT.saturating_sub(kept.len());
            kept.extend_from_slice(&bytes[..bytes.len().min(room)]);
        }
    }

    impl Host for Runner {
        fn run(&mut self, spawn: &Spawn) -> Result<Ended, RunError> {
            let request = Request {
                program: spawn.program.clone(),
                args: spawn.args.clone(),
                cwd: Some(spawn.cwd.clone()),
                env: Vec::new(),
                timeout_ms: Some(spawn.timeout_ms),
            };
            programs::run(&request, None).map(|out| Ended {
                exit_code: out.exit_code,
                timed_out: out.timed_out,
                killed: false,
                stdout: out.stdout,
                stderr: out.stderr,
            })
        }

        fn spawn(&mut self, spawn: &Spawn) -> Result<u64, RunError> {
            let request = process::Request {
                program: spawn.program.clone(),
                args: spawn.args.clone(),
                cwd: Some(spawn.cwd.clone()),
                env: Vec::new(),
                timeout_ms: Some(spawn.timeout_ms),
            };
            let child = process::spawn(&request).map_err(RunError::from)?;
            child.close_stdin();
            self.next += 1;
            self.children.insert(self.next, (child, Vec::new(), Vec::new()));
            Ok(self.next)
        }

        fn poll(&mut self, handle: u64) -> Option<Ended> {
            let Some((child, stdout, stderr)) = self.children.get_mut(&handle) else {
                return Some(Ended { killed: true, ..Ended::default() });
            };
            drain(|max, wait| child.read_stdout(max, wait), stdout);
            drain(|max, wait| child.read_stderr(max, wait), stderr);
            let status = child.status()?;
            // Ended: what it printed last is read before the handle goes.
            drain(|max, wait| child.read_stdout(max, wait), stdout);
            drain(|max, wait| child.read_stderr(max, wait), stderr);
            let (_, stdout, stderr) = self.children.remove(&handle)?;
            Some(Ended { exit_code: status.exit_code, timed_out: status.timed_out, killed: status.killed, stdout, stderr })
        }

        fn kill(&mut self, handle: u64) {
            if let Some((child, _, _)) = self.children.get(&handle) {
                let _ = child.kill();
            }
        }

        fn container(&mut self, args: serde_json::Value) -> Result<serde_json::Value, String> {
            let params = serde_json::json!({ "slot": crate::container::SLOT, "args": args });
            match slots::call(&params.to_string()) {
                Ok(text) => crate::container::answer(&text),
                Err(why) => Err(format!("the Docker plugin could not be called: {why}")),
            }
        }

        fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
            // The empty folder `core.hooksPath` names; git finds no hook there even when it is
            // missing, so a failure here is not one of the run's.
            let _ = std::fs::create_dir_all(crate::hardening::HOOKS_DIR);
            let request = Request {
                program: "git".to_owned(),
                args: run.args.to_vec(),
                cwd: Some(run.cwd.to_owned()),
                env: run.env.to_vec(),
                timeout_ms: Some(run.timeout_ms),
            };
            programs::run(&request, run.stdin)
        }

        fn root(&self) -> PathBuf {
            PathBuf::from(crate::git::WORKSPACE)
        }
    }

    papote_plugin_sdk::export_plugin!(crate::plugin::SecurityPlugin => crate::plugin::SecurityPlugin::new(Box::new(Runner::default())));
}
