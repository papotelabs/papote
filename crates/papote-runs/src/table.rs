//! The table of runs of one workspace (wiki: Runner plugin, Runs).

use crate::env::run_env;
use crate::place::{is_within, resolve_cwd, resolve_program};
use crate::run::{self, Prepared, Run};
use crate::state::{Owner, RunInfo, StoppedBy};
use crate::{Limits, MAX_SCRIPT_NAME_CHARS, RunError};
use papote_core::ids::{IdGen, ScriptRunId};
use papote_core::time::Clock;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// What a new run starts: a script as the plugin read it from `runner.json`, already allowed
/// by the person (the plugin's business, step 4), and who asks.
#[derive(Debug, Clone)]
pub struct NewRun {
    /// The script's name: the key a run of it is found by, compared without case.
    pub script: String,
    /// The program: a bare name searched in the run's `PATH`, or a path from its folder.
    pub program: String,
    /// The arguments, passed whole: no shell reads them.
    pub args: Vec<String>,
    /// The folder, relative to the workspace; `None` for the workspace itself.
    pub cwd: Option<String>,
    /// Additions to the person's environment, in order.
    pub env: Vec<(String, String)>,
    /// Who starts it.
    pub owner: Owner,
    /// The workspace's folder, as it is now.
    pub workspace: PathBuf,
}

/// The runs of one workspace: the live ones and the ended ones the plugin may still read the
/// end of (after a Restart, the stopped run's). When a script starts again, all but its newest
/// ended run are forgotten, as [`Runs::forget`] does once the plugin stored a log: the plugin
/// keeps the history. One table per workspace keeps `maxRuns` per workspace and lets the removal of the
/// plugin end them all ([`Runs::stop_all`]).
///
/// Nothing is persisted: a server restart ends every run with the server (its children die
/// with it) and starts an empty table; ids are ULIDs, so a new run never takes the id of one
/// in the plugin's history.
pub struct Runs {
    ids: Arc<dyn IdGen>,
    clock: Arc<dyn Clock>,
    held: Mutex<Held>,
}

#[derive(Default)]
struct Held {
    /// By id, which sorts by start time.
    runs: BTreeMap<ScriptRunId, Arc<Run>>,
    /// Scripts being started (lowercase), counted against the limit.
    starting: Vec<String>,
    /// The table was ended ([`Runs::stop_all`]): no start begins, and one in flight when it
    /// ended stops what it started.
    closed: bool,
}

impl Runs {
    /// An empty table, whose ids come from `ids` and times from `clock`.
    pub fn new(ids: Arc<dyn IdGen>, clock: Arc<dyn Clock>) -> Self {
        Self {
            ids,
            clock,
            held: Mutex::default(),
        }
    }

    /// Starts a run of `new.script`, unless one is live already ([`RunError::AlreadyRunning`],
    /// with its id) or the workspace has `limits.max_runs` live runs. The environment is the
    /// server's, cleaned and completed by [`run_env`]; the folder and the program are
    /// checked and found by [`resolve_cwd`] and [`resolve_program`]. A failure starts nothing
    /// and says why in a sentence for the person. On a tokio runtime: the run's tasks are
    /// spawned on it.
    pub async fn start(&self, new: NewRun, limits: Limits) -> Result<Arc<Run>, RunError> {
        let limits = limits.clamped();
        let name = new.script.trim();
        if name.is_empty() || name.chars().count() > MAX_SCRIPT_NAME_CHARS {
            return Err(RunError::BadScript(new.script.clone()));
        }
        let key = name.to_lowercase();
        {
            let mut held = self.lock();
            if held.closed {
                return Err(RunError::Cancelled);
            }
            if let Some(live) = held.live_of(&key) {
                return Err(RunError::AlreadyRunning {
                    script: new.script.clone(),
                    run: live.id(),
                });
            }
            if held.starting.contains(&key) {
                return Err(RunError::Starting(new.script.clone()));
            }
            let live = held
                .runs
                .values()
                .filter(|r| r.info().state.is_live())
                .count();
            if live + held.starting.len() >= limits.max_runs {
                return Err(RunError::Limit {
                    max: limits.max_runs,
                });
            }
            held.starting.push(key.clone());
        }
        // Gives the place back however this ends, a cancelled call included.
        let place = Starting { runs: self, key };
        let id = ScriptRunId::generate(self.ids.as_ref());
        let prepared = prepare(id.clone(), new, limits).await;
        let started = prepared.and_then(|p| run::start(p, Arc::clone(&self.clock)));
        let (run, closed) = {
            let mut held = self.lock();
            held.starting.retain(|k| *k != place.key);
            let run = Arc::new(started?);
            if !held.closed {
                held.forget_older_ended(&place.key);
                held.runs.insert(id, Arc::clone(&run));
            }
            (run, held.closed)
        };
        if closed {
            // The table ended while this start was in flight: nothing may outlive it.
            run.stop().await;
            return Err(RunError::Cancelled);
        }
        Ok(run)
    }

    /// Stops the live run of `new.script`, if any, then starts `new`: the old run ends as
    /// `stopped`, the new one has a new id.
    pub async fn restart(&self, new: NewRun, limits: Limits) -> Result<Arc<Run>, RunError> {
        let live = self.lock().live_of(&new.script.trim().to_lowercase());
        if let Some(live) = live {
            live.stop().await;
        }
        self.start(new, limits).await
    }

    /// The run `id`.
    pub fn get(&self, id: &ScriptRunId) -> Result<Arc<Run>, RunError> {
        self.lock()
            .runs
            .get(id)
            .cloned()
            .ok_or_else(|| RunError::NotFound(id.clone()))
    }

    /// The live run of the script `script` (compared without case), if any.
    pub fn live_of(&self, script: &str) -> Option<Arc<Run>> {
        self.lock().live_of(&script.trim().to_lowercase())
    }

    /// Every run held, oldest first.
    pub fn list(&self) -> Vec<RunInfo> {
        self.lock().runs.values().map(|r| r.info()).collect()
    }

    /// Stops run `id` and returns its final record ([`Run::stop`]).
    pub async fn stop(&self, id: &ScriptRunId) -> Result<RunInfo, RunError> {
        let run = self.get(id)?;
        Ok(run.stop().await)
    }

    /// Forgets the ended run `id` and its log, once the plugin has stored them. A live run
    /// is refused: stop it first.
    pub fn forget(&self, id: &ScriptRunId) -> Result<(), RunError> {
        let mut held = self.lock();
        let run = held
            .runs
            .get(id)
            .ok_or_else(|| RunError::NotFound(id.clone()))?;
        if run.info().state.is_live() {
            return Err(RunError::Live(id.clone()));
        }
        held.runs.remove(id);
        Ok(())
    }

    /// Stops every live run whose folder is `folder` or lies inside it ([`is_within`];
    /// `folder` canonical, as [`resolve_cwd`] gives it), all at once, each record carrying
    /// `by`, and waits at most `within` for their trees to end. Returns their records as they
    /// are then: one still live did not end in time (its stop goes on). The runs stay in the
    /// table, readable, as after a Stop.
    pub async fn stop_under(&self, folder: &Path, by: StoppedBy, within: Duration) -> Vec<RunInfo> {
        let under: Vec<Arc<Run>> = self
            .lock()
            .runs
            .values()
            .filter(|r| r.info().state.is_live() && is_within(r.cwd(), folder))
            .cloned()
            .collect();
        for run in &under {
            run.ask_stop(Some(by));
        }
        let all = async {
            for run in &under {
                run.ended().await;
            }
        };
        // Past the bound, the stops go on in each run's own task.
        let _ = tokio::time::timeout(within, all).await;
        under.iter().map(|r| r.info()).collect()
    }

    /// Stops every live run at once and forgets them all (the plugin was removed from the
    /// workspace, or the server is shutting down). The table stays closed: a start in flight
    /// ends what it started and fails with [`RunError::Cancelled`], and later starts are
    /// refused the same way.
    pub async fn stop_all(&self) {
        let all = {
            let mut held = self.lock();
            held.closed = true;
            std::mem::take(&mut held.runs)
        };
        let mut stops = tokio::task::JoinSet::new();
        for run in all.into_values() {
            stops.spawn(async move { run.stop().await });
        }
        while stops.join_next().await.is_some() {}
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl Held {
    fn live_of(&self, key: &str) -> Option<Arc<Run>> {
        self.runs
            .values()
            .find(|r| {
                let info = r.info();
                info.state.is_live() && info.script.trim().to_lowercase() == key
            })
            .cloned()
    }

    /// Before a new run of the script `key` is added: keeps only its newest ended run.
    fn forget_older_ended(&mut self, key: &str) {
        let ended: Vec<ScriptRunId> = self
            .runs
            .values()
            .map(|r| r.info())
            .filter(|i| !i.state.is_live() && i.script.trim().to_lowercase() == key)
            .map(|i| i.id)
            .collect();
        for id in ended.iter().rev().skip(1) {
            self.runs.remove(id);
        }
    }
}

/// Checks the run's environment, folder and program, off the async threads.
async fn prepare(id: ScriptRunId, new: NewRun, limits: Limits) -> Result<Prepared, RunError> {
    let env = run_env(std::env::vars_os(), &id, &new.env, cfg!(windows))?;
    tokio::task::spawn_blocking(move || {
        let cwd = resolve_cwd(&new.workspace, new.cwd.as_deref())?;
        let program = resolve_program(&new.program, &cwd, &env)?;
        Ok(Prepared {
            id,
            script: new.script,
            owner: new.owner,
            program,
            args: new.args,
            cwd,
            env,
            ring_bytes: limits.ring_bytes,
        })
    })
    .await
    .map_err(|_| RunError::Cancelled)?
}

/// A place taken by a run being started; given back if the start is abandoned.
struct Starting<'a> {
    runs: &'a Runs,
    key: String,
}

impl Drop for Starting<'_> {
    fn drop(&mut self) {
        self.runs.lock().starting.retain(|k| *k != self.key);
    }
}
