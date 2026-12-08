//! The container program: `docker`, or `podman` when the `command` setting names it (the only two
//! the plugin is granted), run through the host, its failures said plainly.

use serde_json::Value;

use crate::host::{Host, Run, RunError, RunOutput, WORKSPACE};

pub const PROGRAMS: [&str; 2] = ["docker", "podman"];

/// Why the program did not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DockerError {
    /// Not there for the plugin: not granted, not installed, or a name it cannot run. The text
    /// says which and how to cure it.
    Missing(String),
    /// It ran and failed, or the engine did not answer: Docker's reason.
    Failed(String),
}

impl DockerError {
    pub fn message(&self) -> &str {
        match self {
            DockerError::Missing(text) | DockerError::Failed(text) => text,
        }
    }
}

/// The program the `command` setting names: blank, absent or not a string runs `docker`.
pub fn command(settings: &Value) -> String {
    match settings.get("command").and_then(Value::as_str).map(str::trim) {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => "docker".to_owned(),
    }
}

/// Refuses a program the plugin is not granted, saying how to cure it.
pub fn check(program: &str) -> Result<(), DockerError> {
    if PROGRAMS.contains(&program) {
        return Ok(());
    }
    Err(DockerError::Missing(format!("The Docker command setting names {program}; this plugin can run only docker or podman. Set it to one of those.")))
}

/// The least time a program is given: with less left before the call's deadline, it is not run.
const MIN_RUN_MS: u64 = 500;

/// `timeout_ms`, cut to the time left before the host's deadline; `None` when too little is left.
pub fn time_left(host: &dyn Host, timeout_ms: u32) -> Option<u32> {
    let Some(at) = host.deadline() else { return Some(timeout_ms) };
    let left = at.saturating_sub(host.now_ms());
    (left >= MIN_RUN_MS).then(|| timeout_ms.min(u32::try_from(left).unwrap_or(u32::MAX)))
}

/// Runs `program args` in `cwd` (a folder by its component name) and answers its stdout. Each
/// run, the Docker Desktop retry included, gets at most the time left before the call's deadline
/// ([`Host::deadline`]), so a call answers within its budget whatever the engine does.
pub fn run(host: &mut dyn Host, program: &str, args: &[&str], cwd: Option<&str>, timeout_ms: u32) -> Result<String, DockerError> {
    check(program)?;
    let shown = shown(program, args);
    let out_of_time = || DockerError::Failed(format!("{shown} was not run: the call ran out of time; press Read again."));
    let mut run =
        Run { program: program.to_owned(), args: args.iter().map(|arg| (*arg).to_owned()).collect(), cwd: cwd.unwrap_or(WORKSPACE).to_owned(), timeout_ms };
    run.timeout_ms = time_left(host, timeout_ms).ok_or_else(out_of_time)?;
    let mut output = attempt(host, &run, &shown)?;
    // Windows: without the person's Docker contexts, `docker` asks the classic engine's pipe;
    // Docker Desktop listens on its own. Ask it there, and keep it once it answers.
    if needs_desktop(host, program, output.exit_code, &output.stderr) {
        host.set_docker_host(Some(DESKTOP_PIPE.to_owned()));
        let second = time_left(host, timeout_ms).map(|left| {
            run.timeout_ms = left;
            attempt(host, &run, &shown)
        });
        match second {
            Some(Ok(second)) if !stopped(&String::from_utf8_lossy(&second.stderr)) => output = second,
            _ => host.set_docker_host(None),
        }
    }
    outcome(&shown, output.exit_code, output.timed_out, &output.stdout, &output.stderr)
}

/// How a run is named to the person: `docker ps`.
pub fn shown(program: &str, args: &[&str]) -> String {
    format!("`{program} {}`", args.first().copied().unwrap_or_default())
}

/// Whether a failed run of `docker` asked the classic pipe while no engine is known yet: then
/// Docker Desktop's is worth asking.
pub fn needs_desktop(host: &dyn Host, program: &str, exit_code: Option<i32>, stderr: &[u8]) -> bool {
    program == "docker" && host.docker_host().is_none() && exit_code != Some(0) && String::from_utf8_lossy(stderr).contains(CLASSIC_PIPE)
}

/// Its stdout when it ended well, else what went wrong in the person's words.
pub fn outcome(shown: &str, exit_code: Option<i32>, timed_out: bool, stdout: &[u8], stderr: &[u8]) -> Result<String, DockerError> {
    if timed_out {
        return Err(DockerError::Failed(format!("{shown} did not answer in time; is the engine starting?")));
    }
    if exit_code != Some(0) {
        let stderr = String::from_utf8_lossy(stderr);
        return Err(DockerError::Failed(failure(shown, exit_code, stderr.trim())));
    }
    Ok(String::from_utf8_lossy(stdout).into_owned())
}

/// The pipe `docker` asks on Windows when it knows no context, and Docker Desktop's.
pub const CLASSIC_PIPE: &str = "pipe/docker_engine";
pub const DESKTOP_PIPE: &str = "npipe:////./pipe/dockerDesktopLinuxEngine";

/// One run of `run`, its failure to start said plainly.
fn attempt(host: &mut dyn Host, run: &Run, shown: &str) -> Result<RunOutput, DockerError> {
    let program = run.program.as_str();
    host.run(run).map_err(|error| {
        if matches!(error, RunError::NotGranted(_)) {
            // A program the manifest detects is granted only where it was found: Detect again
            // grants it once it is installed (the SDK's "add the plugin again" is not needed).
            DockerError::Missing(format!("The Docker plugin may not run {program} yet: it was not found when the plugin was added to this workspace."))
        } else if error.is_missing() {
            DockerError::Missing(error.sentence(program, "Docker", run.cwd.as_str()))
        } else {
            DockerError::Failed(format!("failed to run {shown}: {error}"))
        }
    })
}

/// Docker's reason; when the engine is not running, only that and its cure (Docker's own words
/// then name a pipe and elevated privileges, which mislead).
pub fn failure(shown: &str, code: Option<i32>, stderr: &str) -> String {
    if stopped(stderr) {
        return STOPPED.to_owned();
    }
    let code = code.map_or_else(|| "killed".to_owned(), |code| format!("exit {code}"));
    format!("{shown} failed ({code}): {}", gist(stderr))
}

/// The start of what Docker printed: its first lines, not the usage it adds after (a page of
/// help after an unknown flag).
pub fn gist(stderr: &str) -> String {
    let lines: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty()).take_while(|l| !l.starts_with("Usage:")).take(3).collect();
    let text = lines.join(" ");
    if text.chars().count() > 400 { format!("{}…", text.chars().take(399).collect::<String>()) } else { text }
}

/// What the tab says while the engine does not answer.
pub const STOPPED: &str =
    "The Docker engine is not running. Start Docker Desktop (or the Docker engine), wait until it says it is running, then press Read again.";

/// Whether Docker's error says the engine is not running.
pub fn stopped(stderr: &str) -> bool {
    ["Cannot connect to the Docker daemon", "docker_engine", "dockerDesktopLinuxEngine", "is the docker daemon running"]
        .iter()
        .any(|sign| stderr.contains(sign))
}

/// What starts (`on`) or stops the engine: `docker desktop start|stop --detach` (Docker Desktop
/// 4.37 and later, which answers at once while Desktop starts), or `podman machine start|stop`
/// (which waits for the machine). Run in the background ([`crate::actions`]).
pub fn power_args(program: &str, on: bool) -> Vec<String> {
    let verb = if on { "start" } else { "stop" };
    let args: Vec<&str> = if program == "podman" { vec!["machine", verb] } else { vec!["desktop", verb, "--detach"] };
    args.into_iter().map(str::to_owned).collect()
}

/// What to tell the person once the engine's start or stop ended with `result`.
pub fn power_answer(program: &str, on: bool, result: Result<String, DockerError>) -> Result<String, String> {
    match result {
        Ok(_) if program == "podman" => Ok(format!("The Podman machine {}.", if on { "is running" } else { "is stopped" })),
        Ok(_) => Ok(format!("Docker Desktop is {}.", if on { "starting: the containers show once it answers" } else { "stopping" })),
        // An older Docker has no `docker desktop`: it says so, or (with no Docker Desktop CLI
        // plugin to hand) reads `--detach` as one of its own flags.
        Err(DockerError::Failed(message))
            if program != "podman" && (message.contains("not a docker command") || message.contains("unknown flag") || message.contains("unknown command")) =>
        {
            Err(format!(
                "This Docker has no `docker desktop` command (Docker Desktop 4.37 and later have it): {} Docker Desktop yourself, or update it.",
                if on { "start" } else { "stop" }
            ))
        }
        Err(error) if program == "podman" && error.message().contains("already running") && on => Ok("The Podman machine is running.".to_owned()),
        Err(error) => Err(error.message().to_owned()),
    }
}
