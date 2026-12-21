//! The Security plugin's backend (wiki: Security plugin): the built-in checks (`leaks.rs`:
//! credential files, token-shaped lines committed, staged or on disk, literals in build and CI
//! files, remotes with a password, `credential.helper store`), the history (`history.rs`), the
//! scanners as background jobs (`jobs.rs`, in Docker through `container.rs`), the allowlists
//! (`allowlist.rs`), the agent's tools (`tools.rs`), the tab's handlers (`tab.rs`, the checks
//! run by the timer in `checks.rs`) and the Dashboard panel's (`panel.rs`), answered by running `git` through the runner's
//! `papote:plugin/process` in the workspace folder (`/workspace`).
//!
//! The logic is in plain modules, tested natively against real temporary repositories
//! (`cargo test`, git on PATH); only the entry below is compiled for the component. Never print to
//! stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod activity;
pub mod allowlist;
pub mod checks;
pub mod container;
pub mod git;
/// The hardening against a repository's own config, shared with the Git plugin.
pub use papote_plugin_support::hardening;
pub mod history;
pub mod host;
pub mod jobs;
pub mod leaks;
pub mod literals;
pub mod panel;
pub mod parsers;
pub mod paths;
pub mod plugin;
pub mod report;
pub mod salt;
pub mod scanner;
pub mod setup;
pub mod shapes;
pub mod store;
pub mod tab;
pub mod tools;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
mod component {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use crate::host::{Ended, Host, MAX_STDERR, MAX_STDOUT, Run, RunError, RunOutput, Spawn, keep};
    use papote_plugin_sdk::component::{process, slots};
    use papote_plugin_sdk::programs::{self, Request};

    /// A child's output so far: each stream capped, and whether its standard output passed its cap.
    #[derive(Default)]
    struct Output {
        stdout: Vec<u8>,
        stderr: Vec<u8>,
        overflowed: bool,
    }

    /// `git` through the runner, files through `wasi:filesystem` on the pre-open, scanners as the
    /// runner's children, drained on each poll.
    #[derive(Default)]
    struct Runner {
        next: u64,
        children: HashMap<u64, (process::Child, Output)>,
    }

    /// Reads what a stream has now, without waiting, onto `kept`, at most `max` in all; true when
    /// some was dropped.
    fn drain(read: impl Fn(u32, u32) -> Option<Vec<u8>>, kept: &mut Vec<u8>, max: usize) -> bool {
        let mut dropped = false;
        while let Some(bytes) = read(1024 * 1024, 0) {
            if bytes.is_empty() {
                break;
            }
            dropped |= keep(kept, &bytes, max);
        }
        dropped
    }

    /// Reads both streams of `child` onto `output`.
    fn drain_both(child: &process::Child, output: &mut Output) {
        output.overflowed |= drain(|max, wait| child.read_stdout(max, wait), &mut output.stdout, MAX_STDOUT);
        drain(|max, wait| child.read_stderr(max, wait), &mut output.stderr, MAX_STDERR);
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
                overflowed: false,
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
            self.children.insert(self.next, (child, Output::default()));
            Ok(self.next)
        }

        fn poll(&mut self, handle: u64) -> Option<Ended> {
            let Some((child, output)) = self.children.get_mut(&handle) else {
                return Some(Ended { killed: true, ..Ended::default() });
            };
            drain_both(child, output);
            let status = child.status()?;
            // Ended: what it printed last is read before the handle goes.
            drain_both(child, output);
            let (_, Output { stdout, stderr, overflowed }) = self.children.remove(&handle)?;
            Some(Ended { exit_code: status.exit_code, timed_out: status.timed_out, killed: status.killed, stdout, stderr, overflowed })
        }

        fn kill(&mut self, handle: u64) {
            if let Some((child, _)) = self.children.get(&handle) {
                let _ = child.kill();
            }
        }

        fn container(&mut self, args: serde_json::Value) -> Result<serde_json::Value, String> {
            let params = serde_json::json!({ "slot": crate::container::SLOT, "args": args });
            match slots::call(&params.to_string()) {
                Ok(text) => crate::container::answer(&text, crate::container::PROVIDER),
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
