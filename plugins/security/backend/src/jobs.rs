//! Scanners as background jobs (wiki: Security plugin › Slices, S3). A job is a list of steps,
//! each one program: Gitleaks reads the commits then the files; the audits run one per tracked
//! lockfile. A step is started with the host's `spawn`; the runner's timer [`TIMER`] ticks every
//! [`TICK_MS`] and [`Jobs::tick`] polls the step, reads what it printed when it ends, and starts the
//! next. A component answers one call at a time, so nothing waits: each tick is short.
//!
//! **Kept.** A finished job's result goes to `<git dir>/papote-security/results/<scanner>.json`,
//! with the commit it ran at, so `scan` reads it later and says when the repository has moved on.
//! A running job has `jobs/<scanner>.json`. A job file with no job behind it (the component was
//! restarted: its children went with it) becomes an *interrupted* result (open question a).
//! Neither file holds a secret: Gitleaks's values are hashed into ids and dropped (`parsers.rs`).
//!
//! **Docker.** A scanner whose program is missing runs in a container of the one scanners image
//! when the setting `docker` is `auto`, through the Docker plugin (`container.rs`): no
//! capabilities, no new privileges, the repository mounted read-only. The first job that needs a
//! container makes sure the image is built (one build at a time); the others wait on it.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

mod plan;
mod read;

use plan::{Plan, Steps};

use crate::container::{self, Container, Engine, Ensure, Handle, MAX_CONTAINERS};
use crate::git::{Git, Repo};
use crate::host::{Ended, Host, RunError, Spawn};
use crate::parsers::{self, Manager};
use crate::report::{Issue, severity_rank};
use crate::scanner::Scanner;

/// The runner timer that polls the jobs.
pub const TIMER: &str = "jobs";
pub const TICK_MS: u32 = 2_000;

/// A scanner keeps at most this many findings, the most severe first.
pub const MAX_FINDINGS: usize = 500;

/// What a job may take beyond its scanner's time limit: pulling an image, the other steps.
const JOB_MARGIN: Duration = Duration::from_secs(10 * 60);

/// The Docker volume Trivy keeps its database and checks in, between runs, and where it is mounted.
pub const TRIVY_VOLUME: &str = "papote-security-trivy-cache";
pub const TRIVY_CACHE: (&str, &str) = (TRIVY_VOLUME, "/home/scanner/.cache/trivy");
/// The Docker volume cargo-audit keeps its advisory database in, and where it is mounted.
pub const CARGO_CACHE: (&str, &str) = ("papote-security-cargo", "/home/scanner/.cargo");

#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    GitleaksGit,
    GitleaksDir,
    Audit(Manager, String),
    Osv,
    Trufflehog,
    TrivyConfig,
    Semgrep,
    /// The images a compose file names.
    ComposeImages(String),
    TrivyImage(String),
}

impl Kind {
    fn label(&self) -> String {
        match self {
            Kind::GitleaksGit | Kind::Trufflehog => "the history".to_owned(),
            Kind::GitleaksDir => "the files".to_owned(),
            Kind::Audit(manager, lockfile) => format!("{} of {lockfile}", manager.name()),
            Kind::Osv => "the lockfiles".to_owned(),
            Kind::TrivyConfig => "the infrastructure files".to_owned(),
            Kind::Semgrep => "the source".to_owned(),
            Kind::ComposeImages(file) => format!("the images {file} names"),
            Kind::TrivyImage(image) => format!("the image {image}"),
        }
    }

    /// The tool's name, in a failure's sentence.
    fn tool(&self) -> &'static str {
        match self {
            Kind::GitleaksGit | Kind::GitleaksDir => "Gitleaks",
            Kind::Audit(..) => "the audit",
            Kind::Osv => "OSV-Scanner",
            Kind::Trufflehog => "TruffleHog",
            Kind::TrivyConfig | Kind::TrivyImage(_) => "Trivy",
            Kind::Semgrep => "Semgrep",
            Kind::ComposeImages(_) => "docker compose",
        }
    }
}

#[derive(Debug, Clone)]
struct Step {
    kind: Kind,
    spawn: Spawn,
    /// The same step as a container, when the program is missing.
    docker: Option<Container>,
}

struct Running {
    scanner: Scanner,
    steps: VecDeque<Step>,
    current: Option<(Handle, Step)>,
    /// What the job waits for before its next step can start (the image's build, a free container).
    waiting: Option<String>,
    count: usize,
    findings: Vec<Issue>,
    notes: Vec<String>,
    commit: String,
    started_at: u64,
    deadline: Instant,
    via_docker: bool,
    /// The workspace's host path: a path a scanner gives under it is made relative.
    workspace: String,
    /// The images already queued, so two compose files naming one scan it once.
    images: Vec<String>,
    timeout_ms: u32,
    /// How many of its steps started: none, and the job failed.
    ran: usize,
    /// How many of its steps gave a result: none, and the job read nothing, so it failed.
    read: usize,
}

/// A finished job, as kept on disk.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    /// `done`, `failed` or `interrupted`.
    pub state: String,
    /// The commit it ran at; empty with no commit yet.
    pub commit: String,
    pub started_at: u64,
    pub finished_at: u64,
    pub findings: Vec<Issue>,
    pub truncated: bool,
    pub notes: Vec<String>,
    /// Why it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// `docker` when it ran as its image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
}

/// A running job's file: enough to tell it was interrupted.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct JobFile {
    commit: String,
    started_at: u64,
}

#[derive(Default)]
pub struct Jobs {
    running: Vec<Running>,
    /// `<git dir>/papote-security`, once a scan has said where.
    store: Option<PathBuf>,
    /// Whether job files left by an earlier component were looked at.
    swept: bool,
    /// Scanners not started because neither their program nor Docker can run, with why.
    unavailable: Vec<(Scanner, String)>,
    /// Docker and the scanners image, shared by the jobs.
    engine: Engine,
}

/// What a scanner runs: its program, the arguments that print its version (a probe), and
/// whether it needs Docker whatever runs it (the image scan reads Docker's images).
fn requirement(scanner: Scanner) -> Option<(&'static str, &'static [&'static str], bool)> {
    match scanner {
        Scanner::Gitleaks => Some(("gitleaks", &["version"], false)),
        Scanner::Trufflehog => Some(("trufflehog", &["--version"], false)),
        Scanner::Osv => Some(("osv-scanner", &["--version"], false)),
        Scanner::TrivyConfig => Some(("trivy", &["--version"], false)),
        Scanner::Semgrep => Some(("semgrep", &["--version"], false)),
        Scanner::TrivyImage => Some(("trivy", &["--version"], true)),
        Scanner::Dependencies => None,
    }
}

/// The programs a scanner runs here, each with the arguments that print its version.
pub fn local_programs(scanner: Scanner) -> Vec<(&'static str, &'static [&'static str])> {
    match requirement(scanner) {
        Some((program, version, _)) => vec![(program, version)],
        None => vec![("cargo-audit", &["--version"]), ("pnpm", &["--version"]), ("npm", &["--version"])],
    }
}

/// Whether `program` answers its version; why not.
pub(crate) fn program_runs(host: &mut dyn Host, program: &str, version: &[&str]) -> Result<(), String> {
    let probe = Spawn { program: program.to_owned(), args: strings(version), cwd: crate::git::WORKSPACE.to_owned(), timeout_ms: 15_000 };
    match host.run(&probe) {
        Ok(ended) if ended.exit_code == Some(0) => Ok(()),
        Ok(ended) => Err(format!("it did not answer: {}", first_line(&String::from_utf8_lossy(&ended.stderr)))),
        Err(error) if error.is_missing() => Err("it is not installed, or not granted".to_owned()),
        Err(error) => Err(error.to_string()),
    }
}

impl Jobs {
    /// Docker and the scanners image, for `setup` and `prepare`.
    pub fn engine(&mut self) -> &mut Engine {
        &mut self.engine
    }

    /// Whether a job runs or the image is being built: the timer must go on.
    pub fn is_busy(&self) -> bool {
        self.is_running() || self.engine.building()
    }

    /// What `scan` says of the scanners image: a build under way, or the last one that failed.
    pub fn image_status(&self) -> Option<Value> {
        self.engine.status()
    }

    /// How many containers the jobs run now, and the image's build, which Docker counts too.
    fn containers_running(&self) -> usize {
        let runs = self.running.iter().filter(|job| matches!(job.current, Some((Handle::Container(_), _)))).count();
        runs + usize::from(self.engine.building())
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX))
}

/// `<git dir>/papote-security` under the real folder `root`.
pub fn store_dir(root: &Path, repo: &Repo) -> PathBuf {
    repo.common_dir.split('/').fold(root.to_path_buf(), |path, part| path.join(part)).join("papote-security")
}

fn write_json(path: &Path, value: &impl Serialize) {
    let written = (|| -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let staging = path.with_extension("json.writing");
        std::fs::write(&staging, serde_json::to_vec(value).map_err(std::io::Error::other)?)?;
        std::fs::rename(&staging, path)
    })();
    if let Err(error) = written {
        eprintln!("security: {} could not be written: {error}", path.display());
    }
}

/// The time limit of a scanner's runs, from its setting in minutes (default 20).
fn limit(settings: &Value, scanner: Scanner) -> Duration {
    let minutes = settings[scanner.timeout_key()].as_u64().filter(|m| (1..=240).contains(m)).unwrap_or(20);
    Duration::from_secs(minutes * 60)
}

/// The folders Trivy's configuration scan skips (comma-separated globs): never the project's own infrastructure.
const TRIVY_SKIP_DIRS: &str = "**/node_modules,**/target,**/dist,**/.git";

/// Trivy's `--timeout` for a step limited to `timeout_ms`: 90% of it, in whole seconds (a Go
/// duration), so Security's limit is the one that ends a slow scan, not Trivy's default 5 minutes.
fn trivy_timeout(timeout_ms: u32) -> String {
    format!("{}s", (u64::from(timeout_ms) * 9 / 10 / 1000).max(1))
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| (*arg).to_owned()).collect()
}

/// Whether a scanner's container reaches the network: only one that needs it does (TruffleHog
/// verifies, OSV-Scanner asks osv.dev, Trivy fetches its checks, Semgrep the registry's rules);
/// the others, Gitleaks first, run with `--network=none`, for they read every secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Network {
    None,
    Needed,
}

/// How a scanner's container differs from the others: the network, a cache volume, whether it
/// starts in `/src`.
#[derive(Debug, Clone, Copy)]
struct InDocker {
    network: Network,
    cache: Option<(&'static str, &'static str)>,
    workdir: bool,
}

impl InDocker {
    const fn new(network: Network) -> Self {
        Self { network, cache: None, workdir: false }
    }
}

/// The container of a step: `program` and the arguments `tool` gives for the repository at `/src`,
/// run in the scanners image, which holds the repository read-only, no capabilities, no new
/// privileges, never the Docker socket; the network only when `how` says it is needed.
fn container(program: &str, how: InDocker, tool: &[String], timeout_ms: u32) -> Container {
    let mut argv = vec![program.to_owned()];
    argv.extend(tool.iter().cloned());
    Container { argv, network: how.network == Network::Needed, workdir: how.workdir, cache: how.cache, timeout_ms }
}

/// A step that runs `program` in the workspace, or, when it is missing and Docker is allowed, in
/// the scanners image with the repository at `/src`. `tool` gets the repository's path: `.` or `/src`.
fn scanner_step(kind: Kind, program: &str, how: InDocker, tool: impl Fn(&str) -> Vec<String>, timeout_ms: u32, docker_allowed: bool) -> Step {
    Step {
        spawn: Spawn { program: program.to_owned(), args: tool("."), cwd: crate::git::WORKSPACE.to_owned(), timeout_ms },
        docker: docker_allowed.then(|| container(program, how, &tool("/src"), timeout_ms)),
        kind,
    }
}

/// `file://C:/x` or `file:///home/x`: TruffleHog reads a repository by URL. On Windows it keeps
/// the URL's path as is and git gets `/C:/x`, which it reads as `C:/C:/x`: a drive path takes
/// two slashes, not three (checked with TruffleHog 3.100.1).
pub fn file_url(host_path: &str) -> String {
    let path = host_path.replace('\\', "/");
    format!("file://{path}")
}

/// Whether a tracked file is a compose file: `compose*.y(a)ml` or `docker-compose*.y(a)ml`.
fn is_compose_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    (name.starts_with("compose") || name.starts_with("docker-compose")) && (name.ends_with(".yml") || name.ends_with(".yaml"))
}

fn gitleaks_step(kind: Kind, timeout_ms: u32, docker_allowed: bool) -> Step {
    let run = |repository: &str| {
        let mut args = strings(&[if kind == Kind::GitleaksGit { "git" } else { "dir" }, repository]);
        if kind == Kind::GitleaksGit {
            args.push("--log-opts=--all".to_owned());
        }
        args.extend(strings(&["-f", "sarif", "-r", "-", "--no-banner", "--exit-code", "0", "-l", "error"]));
        args
    };
    let spawn = Spawn { program: "gitleaks".to_owned(), args: run("."), cwd: crate::git::WORKSPACE.to_owned(), timeout_ms };
    let docker = docker_allowed.then(|| container("gitleaks", InDocker::new(Network::None), &run("/src"), timeout_ms));
    Step { kind, spawn, docker }
}

impl Jobs {
    pub fn is_running(&self) -> bool {
        !self.running.is_empty()
    }

    /// The scanners running now.
    pub fn running_scanners(&self) -> Vec<Scanner> {
        self.running.iter().map(|job| job.scanner).collect()
    }

    /// Stops a running scanner: kills its step's whole tree and keeps the run as `stopped`, with no
    /// findings. False when it was not running.
    pub fn stop(&mut self, host: &mut dyn Host, scanner: Scanner) -> bool {
        let Some(index) = self.running.iter().position(|job| job.scanner == scanner) else {
            return false;
        };
        let job = self.running.remove(index);
        if let Some((handle, _)) = &job.current {
            kill_handle(host, handle);
        }
        match self.store.clone() {
            Some(store) => finish_as(&store, job, "stopped", Some("stopped before it finished: run it again to read the repository".to_owned())),
            None => drop(job),
        }
        true
    }

    fn running(&self, scanner: Scanner) -> Option<&Running> {
        self.running.iter().find(|job| job.scanner == scanner)
    }

    /// Turns job files no job is behind into *interrupted* results: they were left by a component
    /// that stopped, and its children with it.
    pub fn sweep(&mut self, store: &Path) {
        self.store = Some(store.to_path_buf());
        if self.swept {
            return;
        }
        self.swept = true;
        for scanner in Scanner::ALL {
            let path = store.join("jobs").join(format!("{}.json", scanner.id()));
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            if self.running(scanner).is_some() {
                continue;
            }
            let job: Option<JobFile> = serde_json::from_str(&text).ok();
            let kept = Kept {
                state: "interrupted".to_owned(),
                commit: job.as_ref().map(|job| job.commit.clone()).unwrap_or_default(),
                started_at: job.as_ref().map_or(0, |job| job.started_at),
                finished_at: now_ms(),
                findings: Vec::new(),
                truncated: false,
                notes: Vec::new(),
                message: Some("the plugin stopped while it ran (Papote closed, or the plugin was restarted): run it again".to_owned()),
                via: None,
            };
            write_json(&store.join("results").join(format!("{}.json", scanner.id())), &kept);
            let _ = std::fs::remove_file(&path);
        }
    }

    /// Why `scanner` can run neither as its program nor in the scanners image, None when it can.
    /// Docker is not asked for a scanner that may use it: the first job to need a container does
    /// (and says so when Docker cannot run it); the image scan needs Docker's compose, so it asks.
    fn why_unavailable(&mut self, git: &mut Git, scanner: Scanner, docker_allowed: bool) -> Option<String> {
        let (program, version, docker_always) = requirement(scanner)?;
        let own = program_runs(git.host_mut(), program, version);
        if docker_always {
            if let Err(why) = self.engine.probe(git.host_mut()) {
                return Some(format!("it needs Docker, and {why}"));
            }
            return own.err().map(|why| format!("it needs {program} on this machine, and {why}"));
        }
        match own {
            Err(why) if !docker_allowed => {
                Some(format!("neither {program} ({why}) nor Docker (running scanners in Docker is off: the setting Run scanners in Docker) can run here"))
            }
            _ => None,
        }
    }

    /// Starts `scanner` on the repository; answers what to tell the agent.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        git: &mut Git,
        repo: &Repo,
        root: &Path,
        workspace: &str,
        store: &Path,
        settings: &Value,
        scanner: Scanner,
    ) -> Result<String, String> {
        self.sweep(store);
        if self.running(scanner).is_some() {
            return Ok(format!("{} is already being scanned.", scanner.label()));
        }
        let docker_allowed = settings["docker"].as_str().unwrap_or("auto") != "never";
        // A scanner that can use neither its program nor Docker is not started: it shows as
        // unavailable, with why, and is tried again at the next start.
        self.unavailable.retain(|(s, _)| *s != scanner);
        if let Some(why) = self.why_unavailable(git, scanner, docker_allowed) {
            self.unavailable.push((scanner, why.clone()));
            return Ok(format!("{} was not started: {why}. It is skipped until one of them is available.", scanner.label()));
        }
        let commit = if repo.unborn { String::new() } else { git.ok(&["rev-parse", "HEAD"])?.trim().to_owned() };
        let limit = limit(settings, scanner);
        let timeout_ms = u32::try_from(limit.as_millis()).unwrap_or(u32::MAX);
        let started_at = now_ms();
        let plan = Plan { repo, root, workspace, timeout_ms, docker_allowed };
        let Steps { steps, notes } = plan::steps_for(git, scanner, &plan)?;
        let job = Running {
            scanner,
            count: steps.len(),
            steps,
            current: None,
            waiting: None,
            findings: Vec::new(),
            notes,
            commit: commit.clone(),
            started_at,
            deadline: Instant::now() + limit + JOB_MARGIN,
            via_docker: false,
            workspace: workspace.to_owned(),
            images: Vec::new(),
            timeout_ms,
            ran: 0,
            read: 0,
        };
        write_json(&store.join("jobs").join(format!("{}.json", scanner.id())), &JobFile { commit, started_at });
        self.running.push(job);
        Ok(format!("{} started: it runs in the background, for minutes. Call scan later to read what it found.", scanner.label()))
    }

    /// Starts the next step of every job that has none running; finishes those with none left.
    /// Called after a start and on each tick.
    pub fn advance(&mut self, host: &mut dyn Host) {
        let Some(store) = self.store.clone() else { return };
        let mut free = MAX_CONTAINERS.saturating_sub(self.containers_running());
        let mut finished = Vec::new();
        for (index, job) in self.running.iter_mut().enumerate() {
            if job.current.is_some() {
                continue;
            }
            match start_next(host, job, &mut self.engine, &mut free) {
                Next::Started | Next::Waiting => {}
                Next::Finished => finished.push((index, None)),
                Next::Failed(message) => finished.push((index, Some(message))),
            }
        }
        for (index, message) in finished.into_iter().rev() {
            let job = self.running.remove(index);
            finish(&store, job, message);
        }
    }

    /// One tick: reads the image's build, polls each job's step, reads it when it ended, starts
    /// the next.
    pub fn tick(&mut self, host: &mut dyn Host) {
        self.engine.step(host);
        let Some(store) = self.store.clone() else {
            self.engine.settle();
            return;
        };
        let mut failed = Vec::new();
        for (index, job) in self.running.iter_mut().enumerate() {
            let Some((mut handle, step)) = job.current.take() else { continue };
            if Instant::now() > job.deadline {
                kill_handle(host, &handle);
                failed.push((index, format!("it took longer than its time limit allows, and was stopped during {}", step.kind.label())));
                continue;
            }
            let ended = match poll_handle(host, &mut handle) {
                Ok(Some(ended)) => ended,
                Ok(None) => {
                    job.current = Some((handle, step));
                    continue;
                }
                Err(message) => {
                    failed.push((index, format!("Docker could not be read while it ran {}: {message}", step.kind.label())));
                    continue;
                }
            };
            let in_container = matches!(handle, Handle::Container(_));
            if let Err(message) = read_step(job, &step, &ended, in_container) {
                failed.push((index, message));
            }
        }
        for (index, message) in failed.into_iter().rev() {
            let job = self.running.remove(index);
            finish(&store, job, Some(message));
        }
        self.advance(host);
        self.engine.settle();
    }

    /// What `scan` says of `scanner`: its state and, when it ran, its kept result.
    pub fn state(&self, store: &Path, settings: &Value, scanner: Scanner, head: &str) -> (Value, Option<Kept>) {
        let on = settings[scanner.id()].as_bool().unwrap_or(false);
        let mut state = json!({ "id": scanner.id(), "label": scanner.label(), "on": on });
        if let Some((_, why)) = self.unavailable.iter().find(|(s, _)| *s == scanner) {
            state["state"] = json!("unavailable");
            state["message"] = json!(why);
            state["says"] = json!(format!("Not available here, so not run: {why}."));
            return (state, None);
        }
        if let Some(job) = self.running(scanner) {
            state["state"] = json!("running");
            state["startedAt"] = json!(job.started_at);
            let done = job.count - job.steps.len() - usize::from(job.current.is_some());
            state["step"] = json!(job.current.as_ref().map(|(_, step)| step.kind.label()).or_else(|| job.waiting.clone()));
            state["says"] = json!(format!("Running ({} of {} steps done): it has not finished looking at the repository.", done, job.count));
            return (state, None);
        }
        let kept: Option<Kept> =
            std::fs::read_to_string(store.join("results").join(format!("{}.json", scanner.id()))).ok().and_then(|text| serde_json::from_str(&text).ok());
        match &kept {
            None => {
                state["state"] = json!("notRun");
                state["says"] = json!(if on {
                    "Not run yet: it has not looked at the repository. Pass its id in start to run it."
                } else {
                    "Off in the plugin's settings, and never run."
                });
            }
            Some(kept) => {
                let fresh = kept.commit == head;
                state["state"] = json!(kept.state);
                state["commit"] = json!(kept.commit.chars().take(7).collect::<String>());
                state["finishedAt"] = json!(kept.finished_at);
                state["fresh"] = json!(fresh);
                state["findings"] = json!(kept.findings.len());
                if let Some(via) = &kept.via {
                    state["via"] = json!(via);
                }
                if let Some(message) = &kept.message {
                    state["message"] = json!(message);
                }
                state["says"] = json!(match (kept.state.as_str(), fresh) {
                    ("done", true) => "Done at the current commit.".to_owned(),
                    ("done", false) => "Done at an older commit: out of date, what changed since is not read.".to_owned(),
                    (other, _) => format!("The last run {other}: it says nothing about the repository."),
                });
            }
        }
        (state, kept)
    }
}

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
enum Next {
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
fn start_next(host: &mut dyn Host, job: &mut Running, engine: &mut Engine, free: &mut usize) -> Next {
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
fn kill_handle(host: &mut dyn Host, handle: &Handle) {
    match handle {
        Handle::Local(handle) => host.kill(*handle),
        Handle::Container(reading) => reading.kill(host),
    }
}

/// Reads what a step printed since: `Some` once it has ended.
fn poll_handle(host: &mut dyn Host, handle: &mut Handle) -> Result<Option<Ended>, String> {
    match handle {
        Handle::Local(handle) => Ok(host.poll(*handle)),
        Handle::Container(reading) => reading.poll(host),
    }
}

/// Reads a finished step into the job; `Err` when the job must fail. `in_container`: it ran as a
/// container, so a failure of Docker's own is told apart from the scanner's.
fn read_step(job: &mut Running, step: &Step, ended: &Ended, in_container: bool) -> Result<(), String> {
    let stdout = String::from_utf8_lossy(&ended.stdout);
    let stderr = String::from_utf8_lossy(&ended.stderr);
    if ended.timed_out {
        return Err(format!("{} took longer than its time limit and was stopped", step.kind.label()));
    }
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
pub(crate) fn docker_failure(ended: &Ended, stderr: &str) -> Option<String> {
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
pub(crate) fn first_line(stderr: &str) -> String {
    let line = stderr.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("no message");
    crate::paths::redact(line).chars().take(300).collect()
}

/// Adds a parse to the job: paths under the workspace's host path made relative, notes once each.
fn add(job: &mut Running, parsed: parsers::Parsed) {
    for mut issue in parsed.findings {
        if let Some(inside) = crate::paths::relative_to(&issue.path, &job.workspace).filter(|inside| !inside.is_empty()) {
            issue.path = inside;
        }
        job.findings.push(issue);
    }
    for note in parsed.notes {
        if !job.notes.contains(&note) {
            job.notes.push(note);
        }
    }
}

/// Keeps a job's result, the most severe findings first, one per id.
fn finish(store: &Path, job: Running, message: Option<String>) {
    // Steps ran, and none gave a result (every audit failed, no compose file could be read): the
    // run says nothing about the repository, so it is not "done".
    let message = message.or_else(|| (job.count > 0 && job.read == 0).then(|| format!("none of its {} steps gave a result; the notes say why", job.count)));
    let state = if message.is_some() { "failed" } else { "done" };
    finish_as(store, job, state, message);
}

/// Notes of the form `{file}: {message}` that share a message become one, naming at most three
/// files and counting the rest; a note of one file, or without a file, stays as it is. The order
/// is that of the first appearance.
pub(crate) fn group_notes(notes: Vec<String>) -> Vec<String> {
    // (message, files, the note as it was) per distinct message; a lone file keeps its note.
    let mut groups: Vec<(Option<String>, Vec<String>, String)> = Vec::new();
    for note in notes {
        let split = note.split_once(": ").filter(|(file, _)| !file.is_empty() && !file.contains(char::is_whitespace));
        match split {
            Some((file, message)) => match groups.iter_mut().find(|(known, _, _)| known.as_deref() == Some(message)) {
                Some((_, files, _)) => {
                    if !files.iter().any(|known| known == file) {
                        files.push(file.to_owned());
                    }
                }
                None => groups.push((Some(message.to_owned()), vec![file.to_owned()], note.clone())),
            },
            None => {
                if !groups.iter().any(|(message, _, kept)| message.is_none() && *kept == note) {
                    groups.push((None, Vec::new(), note));
                }
            }
        }
    }
    groups
        .into_iter()
        .map(|(message, files, note)| match message {
            Some(message) if files.len() > 1 => {
                let shown = files.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
                let more = files.len().saturating_sub(3);
                let rest = if more > 0 { format!(" and {more} more") } else { String::new() };
                format!("{message} ({} files: {shown}{rest})", files.len())
            }
            _ => note,
        })
        .collect()
}

/// Keeps a job's result in `state` (`done`, `failed`, `stopped`).
fn finish_as(store: &Path, job: Running, state: &str, message: Option<String>) {
    let mut findings: Vec<Issue> = Vec::new();
    for issue in job.findings {
        if !findings.iter().any(|kept| kept.id == issue.id) {
            findings.push(issue);
        }
    }
    findings.sort_by_key(|issue| severity_rank(issue.severity.as_deref()));
    let truncated = findings.len() > MAX_FINDINGS;
    findings.truncate(MAX_FINDINGS);
    let kept = Kept {
        state: state.to_owned(),
        commit: job.commit,
        started_at: job.started_at,
        finished_at: now_ms(),
        findings: if message.is_some() { Vec::new() } else { findings },
        truncated,
        notes: group_notes(job.notes),
        message,
        via: job.via_docker.then(|| "docker".to_owned()),
    };
    write_json(&store.join("results").join(format!("{}.json", job.scanner.id())), &kept);
    let _ = std::fs::remove_file(store.join("jobs").join(format!("{}.json", job.scanner.id())));
}

#[cfg(test)]
mod file_url_tests {
    use super::file_url;

    #[test]
    fn a_drive_path_takes_two_slashes_and_a_unix_path_three() {
        assert_eq!(file_url(r"C:\projects\papote"), "file://C:/projects/papote");
        assert_eq!(file_url("C:/projects/papote"), "file://C:/projects/papote");
        assert_eq!(file_url("/home/me/repo"), "file:///home/me/repo");
    }
}
