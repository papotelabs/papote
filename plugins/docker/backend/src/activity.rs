//! What Docker tells the tray at the end of Papote's status bar
//! (`papote_plugin_sdk::background`): the background jobs of `jobs.rs` and `actions.rs` while
//! they run, which the person otherwise sees only with the Docker tab open. A compose up (it
//! pulls and builds images, for minutes), a Connections scan, the engine being started or
//! stopped, and containers being started or stopped.
//!
//! The jobs are plain data the tab reads, so the activities are not kept in them: [`Shown`]
//! holds them beside, and [`Shown::sync`], called after every call and tick, begins what runs
//! and is not shown yet and ends what no longer runs. However a job ends (done, failed,
//! stopped, replaced), it is gone from the tray at the next sync.
//!
//! **The engine's boot.** `docker desktop start --detach` answers at once while Docker Desktop
//! goes on starting, for a minute or more. So once that command ended well its activity stays
//! ([`Boot`]) until the engine answers: a `containers` call that listed them, or a `docker
//! version` started in the background every [`PROBE_EVERY_MS`] (never waited for), at most
//! [`BOOT_LIMIT_MS`]. `podman machine start` waits for the machine itself.
//!
//! **Estimates.** A scan ends at the time it was asked to run until. A compose up of a file,
//! and an engine start (its boot included) or stop, are expected to take what the last one that
//! ended well took, kept in memory while the component lives. Containers being started or
//! stopped get none: how long depends on which ones.
//!
//! The scanner containers and the scanners image Docker runs for Security's slot
//! (`security.rs`) are not shown here: Security shows them, under what they are for.

use std::collections::{BTreeMap, BTreeSet};

use papote_plugin_sdk::background::{BackgroundActivity, BackgroundBegin};

use crate::actions::{Action, Kind};
use crate::engine;
use crate::host::{Host, Run, WORKSPACE};
use crate::jobs::{Jobs, State, now};

/// The longest the engine is shown as starting after its start command ended.
pub const BOOT_LIMIT_MS: u64 = 3 * 60 * 1000;
/// How often the engine is asked whether it answers, while it boots.
pub const PROBE_EVERY_MS: u64 = 3_000;
/// How long one such question may take.
const PROBE_TIMEOUT_MS: u32 = 5_000;
/// The name the engine's start goes by, in [`Shown`]'s maps.
const ENGINE_START: &str = "EngineStart";

/// The engine booting after its start command ended well.
struct Boot {
    _activity: BackgroundActivity,
    /// When its start was asked, in seconds since the Unix epoch.
    started_at: u64,
    /// On the host's clock: when to give up, and when to ask the engine next.
    until_ms: u64,
    probe_at_ms: u64,
    /// The `docker version` asked and not ended yet.
    probe: Option<u64>,
}

/// The jobs shown in the tray, by a name of their own (`up:compose.yml`), and how long each
/// took, in seconds, the last time it ended well.
#[derive(Default)]
pub struct Shown {
    running: BTreeMap<String, BackgroundActivity>,
    took: BTreeMap<String, u64>,
    boot: Option<Boot>,
}

/// One job, as the tray needs it.
struct Job<'a> {
    name: String,
    state: State,
    label: String,
    /// When it started and, for a job whose duration says how long the next takes, when it
    /// ended; in seconds since the Unix epoch.
    started_at: u64,
    ended_at: Option<u64>,
    /// When it is known to end (a scan's `until`), in seconds since the Unix epoch.
    until: Option<u64>,
    seen: &'a mut BTreeSet<String>,
}

/// What an action says it is doing ("Starting Docker Desktop…"), as a label.
fn action_label(action: &Action) -> String {
    action.message.as_deref().unwrap_or("Docker is working").trim_end_matches('…').to_owned()
}

impl Shown {
    /// Whether the engine is shown as booting: the timer must go on, to ask it and to give up.
    pub fn booting(&self) -> bool {
        self.boot.is_some()
    }

    /// Brings the tray in line with `jobs`; `program` is the container program.
    pub fn sync(&mut self, jobs: &Jobs, host: &mut dyn Host, program: &str) {
        self.follow_boot(jobs.actions.engine.as_ref(), host, program);
        let mut seen = BTreeSet::new();
        for up in jobs.ups.values() {
            let label = format!("Bringing up {}", up.file);
            self.follow(Job {
                name: format!("up:{}", up.file),
                state: up.state,
                label,
                started_at: up.started_at,
                ended_at: up.ended_at,
                until: None,
                seen: &mut seen,
            });
        }
        for scan in jobs.scans.values() {
            let label = format!("Scanning the connections of {}", scan.project);
            // A single pass (`until` is its start) has no end known ahead.
            let until = Some(scan.until).filter(|until| *until > scan.started_at);
            self.follow(Job {
                name: format!("scan:{}", scan.project),
                state: scan.state,
                label,
                started_at: scan.started_at,
                ended_at: None,
                until,
                seen: &mut seen,
            });
        }
        for action in jobs.actions.list() {
            let ended_at = action.ended_at.filter(|_| action.ids.is_empty());
            let name = format!("{:?}", action.kind);
            self.follow(Job { name, state: action.state, label: action_label(action), started_at: action.started_at, ended_at, until: None, seen: &mut seen });
        }
        self.running.retain(|name, _| seen.contains(name));
    }

    /// Begins `job` when it runs and is not shown; keeps how long it took when it ended well.
    fn follow(&mut self, job: Job<'_>) {
        match job.state {
            State::Running => {
                if !self.running.contains_key(&job.name) {
                    let mut begin = BackgroundBegin::new(job.label);
                    if let Some(until) = job.until {
                        begin = begin.expected_end_at(until.saturating_mul(1000));
                    } else if let Some(secs) = self.took.get(&job.name) {
                        begin = begin.expected_ms(secs.saturating_mul(1000));
                    }
                    self.running.insert(job.name.clone(), begin.start());
                }
                job.seen.insert(job.name);
            }
            State::Done if self.running.contains_key(&job.name) => {
                if let Some(secs) = job.ended_at.map(|ended| ended.saturating_sub(job.started_at)).filter(|secs| *secs > 0) {
                    self.took.insert(job.name, secs);
                }
            }
            _ => {}
        }
    }

    /// The engine answered (a `containers` call listed them): it is no longer booting, and how
    /// long its start took in all is the next one's estimate.
    pub fn engine_answers(&mut self, host: &mut dyn Host) {
        if let Some(boot) = self.boot.take() {
            if let Some(probe) = boot.probe {
                host.kill(probe);
            }
            self.took.insert(ENGINE_START.to_owned(), now().saturating_sub(boot.started_at).max(1));
        }
    }

    /// Keeps the engine's start shown past its command while Docker Desktop boots, asks the
    /// engine whether it answers, and gives up at the limit or when another engine action runs.
    fn follow_boot(&mut self, action: Option<&Action>, host: &mut dyn Host, program: &str) {
        let now_ms = host.now_ms();
        if let Some(action) = action.filter(|action| action.kind == Kind::EngineStart && action.state == State::Done && program != "podman")
            && let Some(activity) = self.running.remove(ENGINE_START)
        {
            activity.set_detail(Some("Waiting for the engine to answer"));
            let (until_ms, probe_at_ms) = (now_ms + BOOT_LIMIT_MS, now_ms + PROBE_EVERY_MS);
            self.boot = Some(Boot { _activity: activity, started_at: action.started_at, until_ms, probe_at_ms, probe: None });
            return;
        }
        let Some(boot) = &mut self.boot else { return };
        let superseded = action.is_some_and(|action| action.state == State::Running);
        if superseded || now_ms >= boot.until_ms || engine::check(program).is_err() {
            if let Some(probe) = boot.probe {
                host.kill(probe);
            }
            self.boot = None;
            return;
        }
        if let Some(probe) = boot.probe {
            let Some(ended) = host.poll(probe) else { return };
            boot.probe = None;
            boot.probe_at_ms = now_ms + PROBE_EVERY_MS;
            if ended.exit_code == Some(0) && !ended.stdout.trim_ascii().is_empty() {
                self.engine_answers(host);
            }
        } else if now_ms >= boot.probe_at_ms {
            let args = ["version", "--format", "{{.Server.Version}}"].map(str::to_owned).to_vec();
            let run = Run { program: program.to_owned(), args, cwd: WORKSPACE.to_owned(), timeout_ms: PROBE_TIMEOUT_MS };
            // An engine that cannot be asked now is asked again later, until the limit.
            boot.probe = host.spawn(&run).ok();
            boot.probe_at_ms = now_ms + PROBE_EVERY_MS;
        }
    }
}
