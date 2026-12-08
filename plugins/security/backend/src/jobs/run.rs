//! Running a job's steps (wiki: Security plugin › How it runs): starting the next one here or in a
//! container, polling it, and reading what it printed, with the sentences that say why a step
//! could not run. Split from `jobs.rs`.

use std::time::{Duration, Instant};

use super::steps::{Kind, Step};
use super::{JOB_MARGIN, Running, read};
use crate::container::{self, Engine, Ensure, Handle};
use crate::host::{Ended, Host, MAX_STDOUT, RunError};
use crate::parsers::Manager;

/// Why `program` could not start, telling apart a program Security was not granted (it was not
/// found when the programs were detected) from one granted but gone, with what cures each.
pub fn cannot_start(error: &RunError, program: &str, cwd: &str) -> String {
    match error {
        RunError::NotGranted(_) => format!(
            "{program} is not granted to Security: it was not found when Security's programs were detected. If it is installed, use Detect again in Settings › Marketplace › Security"
        ),
        RunError::ProgramMissing(_) => {
            format!("{program} was granted but is no longer where it was found: reinstall it, or use Detect again in Settings › Marketplace › Security")
        }
        other => other.sentence(program, "Security", cwd),
    }
}

/// Why a step's program could not start here, when it has no container to fall back to (Docker is
/// off) or the failure is not a missing program, as the job reports it.
fn spawn_failure(step: &Step, error: &RunError) -> String {
    let program = &step.spawn.program;
    let cannot = cannot_start(error, program, &step.spawn.cwd);
    match &step.kind {
        Kind::TrivyImage(_) if error.is_missing() => format!(
            "Scanning built images needs trivy on this machine ({cannot}): its image could only read Docker's images through the Docker socket, which Security never mounts"
        ),
        Kind::Audit(Manager::Cargo, _) if error.is_missing() => format!("{cannot}; `cargo install cargo-audit --locked` installs it"),
        Kind::Audit(..) => cannot,
        _ if error.is_missing() && step.docker.is_none() => format!("{cannot}; running it in Docker is off (the setting Run scanners in Docker)"),
        _ => cannot,
    }
}

/// Why a step that is missing here could not run in a container either. `local` is the local
/// failure when it was seen; `why` what stopped Docker.
fn unrunnable(step: &Step, local: Option<&RunError>, why: &str) -> String {
    let program = &step.spawn.program;
    let Some(local) = local else {
        return format!("{} could not run in Docker: {why}", step.kind.tool());
    };
    let cause = if local.is_missing() { "it is not installed, or not granted".to_owned() } else { local.to_string() };
    let hint = if matches!(step.kind, Kind::Audit(Manager::Cargo, _)) { "; `cargo install cargo-audit --locked` installs it" } else { "" };
    format!("{program} is not available here ({cause}), and Docker cannot run it: {why}{hint}")
}

/// What starting a job's next step came to.
pub enum Next {
    Started,
    /// The next step waits for the image, or for a free container.
    Waiting,
    Finished,
    Failed(String),
}

/// What starting one step came to.
enum Begin {
    Started(Handle),
    /// The step was done at once (a compose file read through Docker).
    Inline,
    Wait(String),
    Failed(String),
}

/// Starts the job's next step; fails the job when it must.
pub fn start_next(host: &mut dyn Host, job: &mut Running, engine: &mut Engine, free: &mut usize) -> Next {
    job.waiting = None;
    while let Some(step) = job.steps.pop_front() {
        match begin(host, job, engine, free, &step) {
            Begin::Started(handle) => {
                job.ran += 1;
                job.current = Some((handle, step));
                return Next::Started;
            }
            Begin::Inline => job.ran += 1,
            Begin::Wait(label) => {
                job.steps.push_front(step);
                job.waiting = Some(label);
                return Next::Waiting;
            }
            Begin::Failed(message) => match &step.kind {
                // An audit that cannot run is a note; the others still run.
                Kind::Audit(_, lockfile) => job.notes.push(format!("{lockfile}: {message}")),
                _ => return Next::Failed(message),
            },
        }
    }
    // Every step was tried and none could start: the job says nothing about the repository.
    if job.count > 0 && job.ran == 0 {
        return Next::Failed(format!("none of its {} programs could start; the notes say why", job.count));
    }
    Next::Finished
}

/// Starts `step`: its program here, or, when it is missing and the step has a container, in the
/// scanners image (once the image is built).
fn begin(host: &mut dyn Host, job: &mut Running, engine: &mut Engine, free: &mut usize, step: &Step) -> Begin {
    if let Kind::ComposeImages(file) = &step.kind {
        return compose(host, job, step, file);
    }
    let mut local = None;
    if !job.via_docker || step.docker.is_none() {
        match host.spawn(&step.spawn) {
            Ok(handle) => return Begin::Started(Handle::Local(handle)),
            Err(error) if error.is_missing() && step.docker.is_some() => {
                job.via_docker = true;
                local = Some(error);
            }
            Err(error) => return Begin::Failed(spawn_failure(step, &error)),
        }
    }
    let Some(container) = &step.docker else {
        return Begin::Failed(format!("{} has no container to run in", step.kind.tool()));
    };
    match engine.ensure(host) {
        Ensure::Ready => {}
        Ensure::Wait => return Begin::Wait(container::BUILDING.to_owned()),
        Ensure::Failed(why) => return Begin::Failed(unrunnable(step, local.as_ref(), &why)),
    }
    if *free == 0 {
        return Begin::Wait("waiting for a free container".to_owned());
    }
    match container::start_run(host, container) {
        Ok(reading) => {
            *free -= 1;
            // The wait for the image is not the scanner's time.
            job.deadline = job.deadline.max(Instant::now() + Duration::from_millis(u64::from(container.timeout_ms)) + JOB_MARGIN);
            Begin::Started(Handle::Container(reading))
        }
        Err(why) if why.starts_with("at most") => Begin::Wait("waiting for a free container".to_owned()),
        Err(why) => Begin::Failed(unrunnable(step, local.as_ref(), &why)),
    }
}

/// Reads a compose file's images through Docker, and queues a scan for each (`read::compose`).
fn compose(host: &mut dyn Host, job: &mut Running, step: &Step, file: &str) -> Begin {
    let ended = match container::compose_images(host, file) {
        Ok(images) => Ended { exit_code: Some(0), stdout: images.join("\n").into_bytes(), ..Ended::default() },
        Err(why) => Ended { exit_code: Some(1), stderr: why.into_bytes(), ..Ended::default() },
    };
    match read_step(job, step, &ended, true) {
        Ok(()) => Begin::Inline,
        Err(message) => Begin::Failed(message),
    }
}

/// Kills a step's program, or its container.
pub fn kill_handle(host: &mut dyn Host, handle: &Handle) {
    match handle {
        Handle::Local(handle) => host.kill(*handle),
        Handle::Container(reading) => reading.kill(host),
    }
}

/// Reads what a step printed since: `Some` once it has ended.
pub fn poll_handle(host: &mut dyn Host, handle: &mut Handle) -> Result<Option<Ended>, String> {
    match handle {
        Handle::Local(handle) => Ok(host.poll(*handle)),
        Handle::Container(reading) => reading.poll(host),
    }
}

/// Reads a finished step into the job; `Err` when the job must fail. `in_container`: it ran as a
/// container, so a failure of Docker's own is told apart from the scanner's.
pub fn read_step(job: &mut Running, step: &Step, ended: &Ended, in_container: bool) -> Result<(), String> {
    if ended.timed_out {
        return Err(format!("{} took longer than its time limit and was stopped", step.kind.label()));
    }
    if ended.overflowed {
        // A cut report cannot be parsed, and a whole one this large would not fit in memory.
        return Err(format!(
            "{} printed more than {} MiB reading {}, more than Security can read: narrow what it scans (its own ignore file), then run it again",
            step.kind.tool(),
            MAX_STDOUT / (1024 * 1024),
            step.kind.label()
        ));
    }
    let stdout = String::from_utf8_lossy(&ended.stdout);
    let stderr = String::from_utf8_lossy(&ended.stderr);
    // The scanner ran in a container and Docker itself failed: say so, not that its output was odd.
    if in_container
        && !matches!(step.kind, Kind::ComposeImages(_))
        && let Some(why) = docker_failure(ended, &stderr)
    {
        return Err(format!("Docker could not run {}'s image: {why}", step.kind.tool()));
    }
    let read = match &step.kind {
        Kind::GitleaksGit | Kind::GitleaksDir => read::gitleaks(job, step, ended, &stdout, &stderr)?,
        Kind::Audit(manager, lockfile) => read::audit(job, *manager, lockfile, &stdout, &stderr)?,
        Kind::ComposeImages(file) => read::compose(job, file, ended, &stdout, &stderr),
        Kind::TrivyImage(image) => read::trivy_image(job, image, ended, &stdout, &stderr)?,
        Kind::Trufflehog => read::trufflehog(job, ended, &stdout, &stderr)?,
        Kind::Osv | Kind::TrivyConfig | Kind::Semgrep => read::parsed_report(job, step, &stdout, &stderr)?,
    };
    if read {
        job.read += 1;
    }
    Ok(())
}

/// Docker's own failure, when the program that ended is `docker` failing before the image ran:
/// exit 125, or its error on the first line (`docker: …`, `Cannot connect to the Docker daemon`).
/// Its first line, and what to do when the engine is not running.
pub fn docker_failure(ended: &Ended, stderr: &str) -> Option<String> {
    let first = first_line(stderr);
    let engine_down = ["error during connect", "docker_engine", "Cannot connect to the Docker daemon", "Is the docker daemon running"]
        .iter()
        .any(|sign| stderr.contains(sign));
    if !(engine_down || ended.exit_code == Some(125) || first.starts_with("docker:")) {
        return None;
    }
    Some(if engine_down {
        format!("the Docker engine is not running ({first}). Start Docker Desktop (or the Docker engine), then run it again")
    } else {
        first
    })
}

/// The first line of a tool's standard error, credentials taken out, cut: never its output.
pub fn first_line(stderr: &str) -> String {
    let line = stderr.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("no message");
    crate::paths::redact(line).chars().take(300).collect()
}
