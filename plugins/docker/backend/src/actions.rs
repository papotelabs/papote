//! What a view call may not wait for (a handler has 15 s, and the component is single-threaded):
//! starting or stopping the engine (`docker desktop start|stop --detach`, `podman machine
//! start|stop`, which waits for the machine), and starting or stopping containers (`docker stop`
//! waits 10 s per container before it kills it). Each is a program started in the background and
//! followed by the runner timer `jobs`, as compose up is (`jobs.rs`); the call answers at once
//! with the action, running, which the tab shows until it ends. One engine action and one
//! containers action at a time; the last of each is kept in memory for the tab.

use serde::Serialize;

use crate::engine::{self, DockerError};
use crate::host::{Ended, Host, Run, WORKSPACE};
use crate::jobs::{State, now};

/// The engine may take minutes to start; `podman machine start` waits for it.
const POWER_TIMEOUT_MS: u32 = 5 * 60 * 1000;
/// `docker stop` waits 10 s per container before it kills it; several stop at once.
const CONTAINERS_TIMEOUT_MS: u32 = 2 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    EngineStart,
    EngineStop,
    Start,
    Stop,
}

impl Kind {
    fn is_engine(self) -> bool {
        matches!(self, Kind::EngineStart | Kind::EngineStop)
    }

    /// The bell's title when it failed.
    pub fn failed_title(self) -> &'static str {
        match self {
            Kind::EngineStart => "Starting the engine failed",
            Kind::EngineStop => "Stopping the engine failed",
            Kind::Start => "Starting containers failed",
            Kind::Stop => "Stopping containers failed",
        }
    }

    fn verb(self) -> &'static str {
        match self {
            Kind::EngineStart | Kind::Start => "start",
            Kind::EngineStop | Kind::Stop => "stop",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    pub kind: Kind,
    /// The containers it starts or stops; empty for the engine.
    pub ids: Vec<String>,
    pub state: State,
    pub started_at: u64,
    pub ended_at: Option<u64>,
    /// What to tell the person: what it does while it runs, how it ended after.
    pub message: Option<String>,
    /// Its failure was told in the bell, whose toast the person saw: the tab does not tell it again.
    pub noticed: bool,
    #[serde(skip)]
    handle: Option<u64>,
    #[serde(skip)]
    run: Option<Run>,
    /// Asked again once on Docker Desktop's engine (the classic pipe was not there).
    #[serde(skip)]
    retried: bool,
}

impl Action {
    fn shown(&self) -> String {
        let args: Vec<&str> = self.run.as_ref().map(|run| run.args.iter().map(String::as_str).collect()).unwrap_or_default();
        engine::shown(self.run.as_ref().map_or("docker", |run| run.program.as_str()), &args)
    }

    fn running_message(&self, program: &str) -> String {
        let count = self.ids.len();
        let containers = if count == 1 { "1 container".to_owned() } else { format!("{count} containers") };
        match (self.kind, program) {
            (Kind::EngineStart, "podman") => "Starting the Podman machine…".to_owned(),
            (Kind::EngineStop, "podman") => "Stopping the Podman machine…".to_owned(),
            (Kind::EngineStart, _) => "Starting Docker Desktop…".to_owned(),
            (Kind::EngineStop, _) => "Stopping Docker Desktop…".to_owned(),
            (Kind::Start, _) => format!("Starting {containers}…"),
            (Kind::Stop, _) => format!("Stopping {containers}…"),
        }
    }

    /// Takes how its program ended: done or failed with what to tell, or asked again on Docker
    /// Desktop's engine.
    fn ended(&mut self, host: &mut dyn Host, ended: &Ended) {
        let program = self.run.as_ref().map_or_else(|| "docker".to_owned(), |run| run.program.clone());
        if !self.retried && engine::needs_desktop(host, &program, ended.exit_code, &ended.stderr) {
            self.retried = true;
            host.set_docker_host(Some(engine::DESKTOP_PIPE.to_owned()));
            if let Some(run) = self.run.clone()
                && let Ok(handle) = host.spawn(&run)
            {
                self.handle = Some(handle);
                return;
            }
            host.set_docker_host(None);
        } else if self.retried && ended.exit_code != Some(0) && engine::stopped(&String::from_utf8_lossy(&ended.stderr)) {
            host.set_docker_host(None);
        }
        let result = if ended.killed && ended.exit_code.is_none() && !ended.timed_out {
            Err(DockerError::Failed(format!("{} was stopped before it ended", self.shown())))
        } else {
            engine::outcome(&self.shown(), ended.exit_code, ended.timed_out, &ended.stdout, &ended.stderr)
        };
        let told = match self.kind {
            Kind::EngineStart | Kind::EngineStop => engine::power_answer(&program, self.kind == Kind::EngineStart, result),
            Kind::Start | Kind::Stop => {
                let count = self.ids.len();
                result
                    .map(|_| {
                        format!("{count} container{} {}.", if count == 1 { "" } else { "s" }, if self.kind == Kind::Start { "started" } else { "stopped" })
                    })
                    .map_err(|error| error.message().to_owned())
            }
        };
        self.handle = None;
        self.ended_at = Some(now());
        (self.state, self.message) = match told {
            Ok(message) => (State::Done, Some(message)),
            Err(message) => (State::Failed, Some(message)),
        };
    }
}

/// The last engine action and the last containers action.
#[derive(Default)]
pub struct Actions {
    pub engine: Option<Action>,
    pub containers: Option<Action>,
}

impl Actions {
    pub fn list(&self) -> Vec<&Action> {
        self.engine.iter().chain(&self.containers).collect()
    }

    pub fn is_running(&self) -> bool {
        self.list().iter().any(|action| action.state == State::Running)
    }

    /// The last action of `kind`'s slot (the engine's, or the containers').
    pub fn last_mut(&mut self, kind: Kind) -> Option<&mut Action> {
        if kind.is_engine() { self.engine.as_mut() } else { self.containers.as_mut() }
    }

    /// Starts `kind` (of the containers `ids`, already checked to be the workspace's) in the
    /// background. An engine action while one runs answers that one; a containers action while
    /// one runs is refused.
    pub fn begin(&mut self, host: &mut dyn Host, program: &str, kind: Kind, ids: Vec<String>) -> Result<Action, String> {
        engine::check(program).map_err(|error| error.message().to_owned())?;
        let slot = if kind.is_engine() { &mut self.engine } else { &mut self.containers };
        if let Some(running) = slot.as_ref().filter(|action| action.state == State::Running) {
            if kind.is_engine() {
                return Ok(running.clone());
            }
            return Err(format!("Docker is still {} containers: wait until it is done.", if running.kind == Kind::Start { "starting" } else { "stopping" }));
        }
        let (args, timeout_ms) = match kind {
            Kind::EngineStart | Kind::EngineStop => (engine::power_args(program, kind == Kind::EngineStart), POWER_TIMEOUT_MS),
            Kind::Start | Kind::Stop => (std::iter::once(kind.verb().to_owned()).chain(ids.iter().cloned()).collect(), CONTAINERS_TIMEOUT_MS),
        };
        let run = Run { program: program.to_owned(), args, cwd: WORKSPACE.to_owned(), timeout_ms };
        let mut action = Action {
            kind,
            ids,
            state: State::Running,
            started_at: now(),
            ended_at: None,
            message: None,
            noticed: false,
            handle: None,
            run: Some(run.clone()),
            retried: false,
        };
        match host.spawn(&run) {
            Ok(handle) => {
                action.handle = Some(handle);
                action.message = Some(action.running_message(program));
            }
            Err(error) => {
                action.state = State::Failed;
                action.ended_at = Some(now());
                action.message = Some(error.sentence(program, "Docker", WORKSPACE));
            }
        }
        *slot = Some(action.clone());
        Ok(action)
    }

    /// Follows the running actions once; answers those that failed now.
    pub fn tick(&mut self, host: &mut dyn Host) -> Vec<Action> {
        let mut failed = Vec::new();
        for action in [&mut self.engine, &mut self.containers].into_iter().flatten().filter(|action| action.state == State::Running) {
            let Some(handle) = action.handle else { continue };
            let Some(ended) = host.poll(handle) else { continue };
            action.ended(host, &ended);
            if action.state == State::Failed {
                failed.push(action.clone());
            }
        }
        failed
    }
}
