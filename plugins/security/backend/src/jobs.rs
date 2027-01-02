//! Scanners as background jobs (wiki: Security plugin › How it runs). A job is a list of steps,
//! each one program: Gitleaks reads the commits then the files; the audits run one per tracked
//! lockfile. A step is started with the host's `spawn`; the runner's timer [`TIMER`] ticks every
//! [`TICK_MS`] and [`Jobs::tick`] polls the step, reads what it printed when it ends, and starts the
//! next. A component answers one call at a time, so nothing waits: each tick is short. The tab's
//! starts are queued ([`Jobs::queue`]) and made by the timer, so a handler never probes a program.
//!
//! **Kept.** A finished job's result goes to `<git dir>/papote-security/results/<scanner>.json`,
//! with the commit it ran at, so `scan` reads it later and says when the repository has moved on;
//! one that cannot be written stays in memory with a note. A running job has `jobs/<scanner>.json`.
//! A job file with no job behind it (the component was restarted: its children went with it)
//! becomes an *interrupted* result. Neither file holds a secret: Gitleaks's values are hashed into
//! ids and dropped (`parsers.rs`).
//!
//! **Docker.** A scanner whose program is missing runs in a container of the one scanners image
//! when the setting `docker` is `auto`, through the Docker plugin (`container.rs`): no
//! capabilities, no new privileges, the repository mounted read-only. The first job that needs a
//! container makes sure the image is built (one build at a time); the others wait on it.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

mod ignored;
mod kept;
mod plan;
mod read;
mod run;
mod shown;
mod state;
mod steps;

pub use kept::{COLLECT_MAX, Kept, KeptState, group_notes};
pub use run::{cannot_start, docker_failure, first_line};
pub use state::unread_note;
pub use steps::TRIVY_CONFIG_FILE;

use kept::{Gathered, JobFile, result_of};
use plan::{Plan, Steps};
use run::{Next, kill_handle, poll_handle, read_step, start_next};
use steps::{Step, TRIVY_CONFIG_TEXT};

use crate::container::{Engine, Handle, MAX_CONTAINERS};
use crate::git::{Git, Repo};
use crate::host::{Ended, Host, Spawn};
use crate::scanner::{Scanner, docker_allowed};

/// The runner timer that polls the jobs (and reads the tab's checks, `checks.rs`).
pub const TIMER: &str = "jobs";
pub const TICK_MS: u32 = 2_000;

/// A scanner keeps at most this many findings, the most severe first.
pub const MAX_FINDINGS: usize = 500;

/// What a job may take beyond its scanner's time limit: pulling an image, the other steps.
const JOB_MARGIN: Duration = Duration::from_secs(10 * 60);

/// How long a program's version probe may take. One that has not answered by then has started,
/// so it is taken as there (a cold start, Python's): the run itself says if it fails.
pub const PROBE_MS: u32 = 4_000;

pub struct Running {
    scanner: Scanner,
    steps: VecDeque<Step>,
    current: Option<(Handle, Step)>,
    /// What the job waits for before its next step can start (the image's build, a free container).
    waiting: Option<String>,
    count: usize,
    gathered: Gathered,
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
    /// The job in the status bar's tray, until the job is dropped.
    shown: shown::Shown,
}

/// What a scanner's start needs besides git: the repository, its folders, the settings.
pub struct Scope<'a> {
    pub repo: &'a Repo,
    /// The real folder `/workspace` names.
    pub root: &'a Path,
    /// The workspace's host path.
    pub workspace: &'a str,
    /// `<git dir>/papote-security`.
    pub store: &'a Path,
    pub settings: &'a Value,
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
    /// Programs that answered their version: not probed again while the component lives.
    answered: HashSet<String>,
    /// Scanners the tab asked for, started by the timer.
    queued: Vec<Scanner>,
    /// Results that could not be written, kept until the plugin stops.
    unsaved: Vec<(Scanner, Kept)>,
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

use crate::store::now_ms;

/// `<git dir>/papote-security` under the real folder `root`.
pub fn store_dir(root: &Path, repo: &Repo) -> PathBuf {
    repo.common_dir.split('/').fold(root.to_path_buf(), |path, part| path.join(part)).join("papote-security")
}

fn results_path(store: &Path, scanner: Scanner) -> PathBuf {
    store.join("results").join(format!("{}.json", scanner.id()))
}

fn job_path(store: &Path, scanner: Scanner) -> PathBuf {
    store.join("jobs").join(format!("{}.json", scanner.id()))
}

/// The time limit of a scanner's runs, from its setting in minutes (default 20).
fn limit(settings: &Value, scanner: Scanner) -> Duration {
    let minutes = settings[scanner.timeout_key()].as_u64().filter(|m| (1..=240).contains(m)).unwrap_or(20);
    Duration::from_secs(minutes * 60)
}

impl Jobs {
    /// Docker and the scanners image, for `setup` and `prepare`.
    pub fn engine(&mut self) -> &mut Engine {
        &mut self.engine
    }

    /// Whether a job runs, one is queued, or the image is being built: the timer must go on.
    pub fn is_busy(&self) -> bool {
        self.is_running() || !self.queued.is_empty() || self.engine.building()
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

    pub fn is_running(&self) -> bool {
        !self.running.is_empty()
    }

    /// The scanners running or queued now.
    pub fn running_scanners(&self) -> Vec<Scanner> {
        self.running.iter().map(|job| job.scanner).chain(self.queued.iter().copied()).collect()
    }

    /// Whether `program` answers its version; why not. One that answered once is not asked again.
    pub fn program_runs(&mut self, host: &mut dyn Host, program: &str, version: &[&str]) -> Result<(), String> {
        if self.answered.contains(program) {
            return Ok(());
        }
        let args = version.iter().map(|arg| (*arg).to_owned()).collect();
        let probe = Spawn { program: program.to_owned(), args, cwd: crate::git::WORKSPACE.to_owned(), timeout_ms: PROBE_MS };
        let found = match host.run(&probe) {
            Ok(ended) if ended.exit_code == Some(0) || ended.timed_out => Ok(()),
            Ok(ended) => Err(format!("it did not answer: {}", first_line(&String::from_utf8_lossy(&ended.stderr)))),
            Err(error) if error.is_missing() => Err("it is not installed, or not granted".to_owned()),
            Err(error) => Err(error.to_string()),
        };
        if found.is_ok() {
            self.answered.insert(program.to_owned());
        }
        found
    }

    /// Keeps a result: written to its file, else in memory with a note saying so.
    fn keep(&mut self, store: &Path, scanner: Scanner, mut kept: Kept) {
        self.unsaved.retain(|(s, _)| *s != scanner);
        let path = results_path(store, scanner);
        if let Err(error) = crate::store::write_json(&path, &kept) {
            eprintln!("security: {} could not be written: {error}", path.display());
            kept.notes.push(format!("Its result could not be saved in the repository's git folder ({error}), so it is kept only until the plugin stops."));
            self.unsaved.push((scanner, kept));
        }
        let _ = std::fs::remove_file(job_path(store, scanner));
    }

    /// The last result of `scanner`: the one kept in memory, else its file.
    fn kept(&self, store: &Path, scanner: Scanner) -> Option<Kept> {
        if let Some((_, kept)) = self.unsaved.iter().find(|(s, _)| *s == scanner) {
            return Some(kept.clone());
        }
        std::fs::read_to_string(results_path(store, scanner)).ok().and_then(|text| serde_json::from_str(&text).ok())
    }

    /// Keeps a finished job's result, the most severe findings first, one per id.
    fn finish(&mut self, store: &Path, job: Running, message: Option<String>) {
        // Steps ran, and none gave a result (every audit failed, no compose file could be read): the
        // run says nothing about the repository, so it is not "done".
        let message = message.or_else(|| (job.count > 0 && job.read == 0).then(|| format!("none of its {} steps gave a result; the notes say why", job.count)));
        let state = if message.is_some() { KeptState::Failed } else { KeptState::Done };
        let scanner = job.scanner;
        self.keep(store, scanner, result_of(job, state, message, now_ms()));
    }

    /// Stops a running or queued scanner: kills its step's whole tree and keeps the run as
    /// `stopped`, with no findings. False when it was neither.
    pub fn stop(&mut self, host: &mut dyn Host, scanner: Scanner) -> bool {
        if let Some(index) = self.queued.iter().position(|s| *s == scanner) {
            self.queued.remove(index);
            return true;
        }
        let Some(index) = self.running.iter().position(|job| job.scanner == scanner) else {
            return false;
        };
        let job = self.running.remove(index);
        if let Some((handle, _)) = &job.current {
            kill_handle(host, handle);
        }
        if let Some(store) = self.store.clone() {
            let message = Some("stopped before it finished: run it again to read the repository".to_owned());
            self.keep(&store, scanner, result_of(job, KeptState::Stopped, message, now_ms()));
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
            let Ok(text) = std::fs::read_to_string(job_path(store, scanner)) else { continue };
            if self.running(scanner).is_some() {
                continue;
            }
            let job: Option<JobFile> = serde_json::from_str(&text).ok();
            let kept = Kept {
                state: KeptState::Interrupted,
                commit: job.as_ref().map(|job| job.commit.clone()).unwrap_or_default(),
                started_at: job.as_ref().map_or(0, |job| job.started_at),
                finished_at: now_ms(),
                findings: Vec::new(),
                truncated: false,
                notes: Vec::new(),
                message: Some("the plugin stopped while it ran (Papote closed, or the plugin was restarted): run it again".to_owned()),
                via: None,
            };
            self.keep(store, scanner, kept);
        }
    }

    /// Why `scanner` can run neither as its program nor in the scanners image, None when it can.
    /// Docker is not asked for a scanner that may use it: the first job to need a container does
    /// (and says so when Docker cannot run it); the image scan needs Docker's compose, so it asks.
    fn why_unavailable(&mut self, host: &mut dyn Host, scanner: Scanner, docker_allowed: bool) -> Option<String> {
        let (program, version, docker_always) = requirement(scanner)?;
        let own = self.program_runs(host, program, version);
        if docker_always {
            if let Err(why) = self.engine.probe(host) {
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

    /// Whether scanners wait for the timer to start them.
    pub fn has_queued(&self) -> bool {
        !self.queued.is_empty()
    }

    /// Queues `scanner` for the timer to start; false when it already runs or waits.
    pub fn queue(&mut self, scanner: Scanner) -> bool {
        if self.running(scanner).is_some() || self.queued.contains(&scanner) {
            return false;
        }
        self.queued.push(scanner);
        true
    }

    /// Starts the queued scanners: the first, then more while `until` has not passed. One that
    /// cannot start keeps a failed result saying why.
    pub fn start_queued(&mut self, git: &mut Git, scope: &Scope, until: Instant) {
        let mut first = true;
        while !self.queued.is_empty() && (first || Instant::now() < until) {
            first = false;
            let scanner = self.queued.remove(0);
            if let Err(why) = self.start(git, scope, scanner) {
                self.fail_start(scope.store, scanner, &why);
            }
        }
    }

    /// The queued scanners could not start, none of them, for `why` (the repository cannot be read).
    pub fn fail_queued(&mut self, why: &str) {
        for scanner in std::mem::take(&mut self.queued) {
            self.unavailable.retain(|(s, _)| *s != scanner);
            self.unavailable.push((scanner, why.to_owned()));
        }
    }

    /// Keeps a failed result for a scanner that could not start.
    pub fn fail_start(&mut self, store: &Path, scanner: Scanner, why: &str) {
        let at = now_ms();
        let kept = Kept {
            state: KeptState::Failed,
            commit: String::new(),
            started_at: at,
            finished_at: at,
            findings: Vec::new(),
            truncated: false,
            notes: Vec::new(),
            message: Some(format!("it could not start: {why}")),
            via: None,
        };
        self.keep(store, scanner, kept);
    }

    /// Starts `scanner` on the repository; answers what to tell the agent.
    pub fn start(&mut self, git: &mut Git, scope: &Scope, scanner: Scanner) -> Result<String, String> {
        self.sweep(scope.store);
        if self.running(scanner).is_some() {
            return Ok(format!("{} is already being scanned.", scanner.label()));
        }
        let docker_allowed = docker_allowed(scope.settings);
        // A scanner that can use neither its program nor Docker is not started: it shows as
        // unavailable, with why, and is tried again at the next start.
        self.unavailable.retain(|(s, _)| *s != scanner);
        if let Some(why) = self.why_unavailable(git.host_mut(), scanner, docker_allowed) {
            self.unavailable.push((scanner, why.clone()));
            return Ok(format!("{} was not started: {why}. It is skipped until one of them is available.", scanner.label()));
        }
        if matches!(scanner, Scanner::TrivyConfig | Scanner::TrivyImage) {
            let path = git.host_mut().data().join(TRIVY_CONFIG_FILE);
            crate::store::write_atomic(&path, TRIVY_CONFIG_TEXT.as_bytes())
                .map_err(|error| format!("Security could not write its Trivy configuration in its own folder: {error}"))?;
        }
        let repo = scope.repo;
        let commit = if repo.unborn { String::new() } else { git.ok(&["rev-parse", "HEAD"])?.trim().to_owned() };
        let limit = limit(scope.settings, scanner);
        let timeout_ms = u32::try_from(limit.as_millis()).unwrap_or(u32::MAX);
        let started_at = now_ms();
        let plan = Plan { repo, root: scope.root, workspace: scope.workspace, timeout_ms, docker_allowed };
        let Steps { steps, notes } = plan::steps_for(git, scanner, &plan)?;
        let job = Running {
            scanner,
            count: steps.len(),
            steps,
            current: None,
            waiting: None,
            gathered: Gathered::default(),
            notes,
            commit: commit.clone(),
            started_at,
            deadline: Instant::now() + limit + JOB_MARGIN,
            via_docker: false,
            workspace: scope.workspace.to_owned(),
            images: Vec::new(),
            timeout_ms,
            ran: 0,
            read: 0,
            shown: shown::begin(scanner, self.kept(scope.store, scanner).as_ref()),
        };
        if let Err(error) = crate::store::write_json(&job_path(scope.store, scanner), &JobFile { commit, started_at }) {
            eprintln!("security: the job file of {} could not be written: {error}", scanner.id());
        }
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
                Next::Started | Next::Waiting => shown::step(job),
                Next::Finished => finished.push((index, None)),
                Next::Failed(message) => finished.push((index, Some(message))),
            }
        }
        for (index, message) in finished.into_iter().rev() {
            let job = self.running.remove(index);
            self.finish(&store, job, message);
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
            let ended: Ended = match poll_handle(host, &mut handle) {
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
            self.finish(&store, job, Some(message));
        }
        self.advance(host);
        self.engine.settle();
    }
}
