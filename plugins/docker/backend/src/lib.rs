//! The Docker plugin's backend (wiki: Docker plugin):
//! the workspace's Docker files (`files.rs`), its containers (`containers.rs`), their logs
//! (`logs.rs`), compose up and the Connections scan as background jobs (`jobs.rs`,
//! `sockets.rs`), and the links compose configures (`configured.rs`). The view's calls are in
//! `plugin.rs`. The logic is tested natively against a fake engine; only the entry below is
//! compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod actions;
pub mod activity;
pub mod configured;
pub mod containers;
pub mod engine;
pub mod files;
pub mod files_cache;
pub mod host;
pub mod image;
pub mod jobs;
pub mod logs;
pub mod notices;
pub mod plugin;
pub mod probe;
pub mod runner;
pub mod security;
pub mod security_hide;
pub mod security_sweep;
pub mod sockets;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
mod component {
    use std::path::PathBuf;
    use std::sync::OnceLock;
    use std::time::Instant;

    use crate::host::{Ended, Host, Run, RunError, RunOutput, WORKSPACE};
    use crate::runner::{Child, Children, Status};
    use papote_plugin_sdk::component::process;
    use papote_plugin_sdk::programs::{self, Request};

    /// The SDK's child, read without waiting.
    struct Process(process::Child);

    impl Child for Process {
        fn read_stdout(&self, max: u32) -> Option<Vec<u8>> {
            self.0.read_stdout(max, 0)
        }
        fn read_stderr(&self, max: u32) -> Option<Vec<u8>> {
            self.0.read_stderr(max, 0)
        }
        fn status(&self) -> Option<Status> {
            self.0.status().map(|s| Status { exit_code: s.exit_code, timed_out: s.timed_out, killed: s.killed })
        }
        fn kill(&self) {
            let _ = self.0.kill();
        }
    }

    #[derive(Default)]
    struct Runner {
        children: Children<Process>,
        docker_host: Option<String>,
        deadline: Option<u64>,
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
            if !stdin.is_empty()
                && let Err(error) = child.write_stdin(stdin)
            {
                let _ = child.kill();
                return Err(RunError::Failed(format!("could not write the program's input: {error}")));
            }
            child.close_stdin();
            Ok(self.children.add(Process(child)))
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

        fn output(&mut self, handle: u64, max: usize) -> (Vec<u8>, Vec<u8>) {
            self.children.output(handle, max)
        }

        fn poll(&mut self, handle: u64) -> Option<Ended> {
            self.children.poll(handle)
        }

        fn kill(&mut self, handle: u64) {
            self.children.kill(handle);
        }

        fn now_ms(&self) -> u64 {
            static START: OnceLock<Instant> = OnceLock::new();
            u64::try_from(START.get_or_init(Instant::now).elapsed().as_millis()).unwrap_or(u64::MAX)
        }

        fn deadline(&self) -> Option<u64> {
            self.deadline
        }

        fn set_deadline(&mut self, at: Option<u64>) {
            self.deadline = at;
        }
    }

    papote_plugin_sdk::export_plugin!(crate::plugin::DockerPlugin => crate::plugin::DockerPlugin::new(Box::new(Runner::default())));
}
