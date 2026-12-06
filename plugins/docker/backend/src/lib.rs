//! The Docker plugin's backend (wiki: Docker plugin):
//! the workspace's Docker files (`files.rs`), its containers (`containers.rs`), their logs
//! (`logs.rs`), compose up and the Connections scan as background jobs (`jobs.rs`,
//! `sockets.rs`), and the links compose configures (`configured.rs`). The view's calls are in
//! `plugin.rs`. The logic is tested natively against a fake engine; only the entry below is
//! compiled for the component. Never print to stdout: `eprintln!` is the log.

pub mod configured;
pub mod containers;
pub mod engine;
pub mod files;
pub mod host;
pub mod image;
pub mod jobs;
pub mod logs;
pub mod plugin;
pub mod security;
pub mod sockets;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
mod component {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use crate::host::{Ended, Host, Run, RunError, RunOutput, WORKSPACE};
    use papote_plugin_sdk::component::process;
    use papote_plugin_sdk::programs::{self, Request};

    /// Kept at most of each stream of a background program.
    const MAX_OUTPUT: usize = 8 * 1024 * 1024;

    #[derive(Default)]
    struct Runner {
        next: u64,
        children: HashMap<u64, (process::Child, Vec<u8>, Vec<u8>)>,
        docker_host: Option<String>,
    }

    impl Runner {
        fn env(&self) -> Vec<(String, String)> {
            self.docker_host.iter().map(|host| ("DOCKER_HOST".to_owned(), host.clone())).collect()
        }

        /// Starts `run` in the background, writes `stdin` to it and closes its input.
        fn start(&mut self, run: &Run, stdin: &[u8]) -> Result<u64, RunError> {
            let request = process::Request {
                program: run.program.clone(),
                args: run.args.clone(),
                cwd: Some(run.cwd.clone()),
                env: self.env(),
                timeout_ms: Some(run.timeout_ms),
            };
            let child = process::spawn(&request).map_err(RunError::from)?;
            if !stdin.is_empty() {
                if let Err(error) = child.write_stdin(stdin) {
                    let _ = child.kill();
                    return Err(RunError::Failed(format!("could not write the program's input: {error}")));
                }
            }
            child.close_stdin();
            self.next += 1;
            self.children.insert(self.next, (child, Vec::new(), Vec::new()));
            Ok(self.next)
        }
    }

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
        fn docker_host(&self) -> Option<String> {
            self.docker_host.clone()
        }

        fn set_docker_host(&mut self, host: Option<String>) {
            self.docker_host = host;
        }

        fn run(&mut self, run: &Run) -> Result<RunOutput, RunError> {
            let request =
                Request { program: run.program.clone(), args: run.args.clone(), cwd: Some(run.cwd.clone()), env: self.env(), timeout_ms: Some(run.timeout_ms) };
            programs::run(&request, None)
        }

        fn root(&self) -> PathBuf {
            PathBuf::from(WORKSPACE)
        }

        fn spawn(&mut self, run: &Run) -> Result<u64, RunError> {
            self.start(run, &[])
        }

        fn spawn_with_stdin(&mut self, run: &Run, stdin: &[u8]) -> Result<u64, RunError> {
            self.start(run, stdin)
        }

        fn output(&mut self, handle: u64) -> (Vec<u8>, Vec<u8>) {
            let Some((child, stdout, stderr)) = self.children.get_mut(&handle) else { return (Vec::new(), Vec::new()) };
            drain(|max, wait| child.read_stdout(max, wait), stdout);
            drain(|max, wait| child.read_stderr(max, wait), stderr);
            (stdout.clone(), stderr.clone())
        }

        fn poll(&mut self, handle: u64) -> Option<Ended> {
            let Some((child, stdout, stderr)) = self.children.get_mut(&handle) else {
                return Some(Ended { killed: true, ..Ended::default() });
            };
            drain(|max, wait| child.read_stdout(max, wait), stdout);
            drain(|max, wait| child.read_stderr(max, wait), stderr);
            let status = child.status()?;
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
    }

    papote_plugin_sdk::export_plugin!(crate::plugin::DockerPlugin => crate::plugin::DockerPlugin::new(Box::new(Runner::default())));
}
