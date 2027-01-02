//! The plugin's part of the protocol: the Docker tab's calls (by name) and the
//! runner timer `jobs` that follows compose up, the scans and the actions, telling in the bell
//! those that fail in the background (`notices.rs`). No agent tools.

use std::collections::BTreeSet;

use papote_plugin_sdk::{Outbox, Plugin, RpcError};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::actions::Kind;
use crate::activity::Shown;
use crate::configured::{self, Link, Source};
use crate::containers::{self, Container, Listing};
use crate::engine;
use crate::files_cache::FilesCache;
use crate::host::Host;
use crate::image;
use crate::jobs::{self, Jobs};
use crate::logs;
use crate::notices::Notices;
use crate::probe::Probe;
use crate::security::{self, Security};
use crate::sockets::Target;

/// Cut further to the call's time left (`engine::run`).
const CONFIG_TIMEOUT_MS: u32 = 10_000;
/// What a view call may spend running programs: inside the handler's 15 s, with room to answer.
pub const HANDLER_BUDGET_MS: u64 = 12_000;
/// What a `security.container` call may spend: the core's `slot.call` ends within 10 s.
pub const SLOT_BUDGET_MS: u64 = 8_000;

pub struct DockerPlugin {
    host: Box<dyn Host>,
    pub settings: Value,
    pub jobs: Jobs,
    /// The scanner containers Security runs through the slot `security.container`.
    security: Security,
    /// The containers' last `state` (`available`, `missing`, `unavailable`), to tell a change once.
    engine_state: Option<String>,
    /// The engine's answer while it cannot list the containers, kept a short while (`probe.rs`).
    probe: Probe,
    /// The workspace's Docker files, kept between polls.
    pub files: FilesCache,
    /// The running jobs in the status bar's tray (`activity.rs`).
    shown: Shown,
    /// The bell entries sent, to send none Papote would drop (`notices.rs`).
    notices: Notices,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct All {
    #[serde(default)]
    all: bool,
    /// Read again: ask the engine whatever is kept of its last answer.
    #[serde(default)]
    fresh: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ids {
    ids: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    file: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LogsArgs {
    id: String,
    lines: Option<u32>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Project {
    project: Option<String>,
    /// Read again (`connections` only), as [`All`]'s.
    #[serde(default)]
    fresh: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScanArgs {
    project: String,
    /// 0: one pass; absent: the `scanSeconds` setting.
    seconds: Option<u64>,
}

fn args<T: for<'de> Deserialize<'de>>(params: &Value) -> Result<T, String> {
    let params = if params.is_null() { json!({}) } else { params.clone() };
    serde_json::from_value(params).map_err(|error| format!("invalid arguments: {error}"))
}

fn to_value(value: impl serde::Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|error| error.to_string())
}

impl DockerPlugin {
    pub fn new(host: Box<dyn Host>) -> Self {
        Self {
            host,
            settings: json!({}),
            jobs: Jobs::default(),
            security: Security::default(),
            engine_state: None,
            probe: Probe::default(),
            files: FilesCache::default(),
            shown: Shown::default(),
            notices: Notices::default(),
        }
    }

    fn program(&self) -> String {
        engine::command(&self.settings)
    }

    fn setting(&self, key: &str, default: u64, min: u64, max: u64) -> u64 {
        self.settings.get(key).and_then(Value::as_u64).unwrap_or(default).clamp(min, max)
    }

    /// Every image a workspace compose file names, from the kept walk.
    fn images(&mut self) -> Vec<String> {
        let (root, now) = (self.host.root(), self.host.now_ms());
        self.files.get(&root, now).images()
    }

    /// Whether `file` is a compose file of the workspace: in the kept walk, else in a new one
    /// (it may have been added since).
    fn is_compose_file(&mut self, file: &str) -> bool {
        let (root, now) = (self.host.root(), self.host.now_ms());
        let listed = |files: &crate::files::DockerFiles| files.compose_files.iter().any(|compose| compose.path == file);
        listed(self.files.get(&root, now)) || listed(self.files.fresh(&root, now))
    }

    /// Answers one call within its budget: every program it runs gets at most the time left.
    pub fn call(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        let budget = if method == "security_container" { SLOT_BUDGET_MS } else { HANDLER_BUDGET_MS };
        let deadline = self.host.now_ms() + budget;
        self.host.set_deadline(Some(deadline));
        let answer = self.answer(method, params);
        self.host.set_deadline(None);
        if method == "containers" && answer.as_ref().is_ok_and(|listed| listed["state"] == "available") {
            self.shown.engine_answers(self.host.as_mut());
        }
        let program = self.program();
        self.shown.sync(&self.jobs, self.host.as_mut(), &program);
        answer
    }

    fn answer(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        let program = self.program();
        match method {
            "files" => {
                let (root, now) = (self.host.root(), self.host.now_ms());
                to_value(self.files.fresh(&root, now))
            }
            "settings" => Ok(json!({
                "command": program,
                "refreshSeconds": self.setting("refreshSeconds", 10, 2, 300),
                "scanSeconds": self.setting("scanSeconds", 20, 5, 120),
                "sharedCallers": self.setting("sharedCallers", 6, 0, 100),
                "logLines": logs::lines_setting(&self.settings),
            })),
            "containers" => {
                let All { all, fresh } = args(params)?;
                let images = self.images();
                let listing = if all { Listing::Machine } else { Listing::Project };
                to_value(self.probe.list(self.host.as_mut(), &program, &images, listing, fresh).containers)
            }
            // Background actions (`actions.rs`): answered at once, followed by the `jobs` timer.
            "start" | "stop" => {
                let Ids { ids } = args(params)?;
                let images = self.images();
                containers::check_ids(self.host.as_mut(), &program, &images, &ids, method)?;
                let kind = if method == "start" { Kind::Start } else { Kind::Stop };
                to_value(self.jobs.actions.begin(self.host.as_mut(), &program, kind, ids)?)
            }
            "engineStart" | "engineStop" => {
                args::<Nothing>(params)?;
                let kind = if method == "engineStart" { Kind::EngineStart } else { Kind::EngineStop };
                // The engine is about to change: what it last said is asked again at once.
                self.probe.forget();
                to_value(self.jobs.actions.begin(self.host.as_mut(), &program, kind, Vec::new())?)
            }
            "actions" => {
                args::<Nothing>(params)?;
                to_value(self.jobs.actions.list())
            }
            "up" => {
                let File { file } = args(params)?;
                if !self.is_compose_file(&file) {
                    return Err(format!("{file} is not one of this workspace's compose files"));
                }
                engine::check(&program).map_err(|error| error.message().to_owned())?;
                to_value(self.jobs.up(self.host.as_mut(), &program, &file)?)
            }
            "upRuns" => to_value(self.jobs.ups.values().collect::<Vec<_>>()),
            "logs" => {
                let LogsArgs { id, lines } = args(params)?;
                let images = self.images();
                let (containers, _) = containers::project_containers(self.host.as_mut(), &program, &images)?;
                let ids: Vec<String> = containers.into_iter().map(|container| container.id).collect();
                let lines = lines.map_or_else(|| logs::lines_setting(&self.settings), |n| n.clamp(1, 1000));
                to_value(logs::read(self.host.as_mut(), &program, &ids, &id, lines)?)
            }
            "connections" => {
                let Project { project, fresh } = args(params)?;
                Ok(self.connections(&program, project, fresh))
            }
            "scan" => self.start_scan(&program, params),
            "scanState" => {
                let Project { project, .. } = args(params)?;
                Ok(match project {
                    Some(project) => self.jobs.scans.get(&project).map_or(json!({ "state": "idle" }), |scan| json!(scan)),
                    None => to_value(self.jobs.scans.values().collect::<Vec<_>>())?,
                })
            }
            "scanStop" => {
                let Project { project, .. } = args(params)?;
                to_value(self.jobs.stop_scan(self.host.as_mut(), project.as_deref())?)
            }
            "security_container" => {
                let root = self.host.root();
                self.security.call(self.host.as_mut(), &program, params, &|file| security::is_compose_file(&root, file))
            }
            _ => Err(format!("no-method:{method}")),
        }
    }

    /// The `scan` call: starts a scan of a project's containers with the helper image setting.
    fn start_scan(&mut self, program: &str, params: &Value) -> Result<Value, String> {
        let ScanArgs { project, seconds } = args(params)?;
        let seconds = seconds.unwrap_or_else(|| self.setting("scanSeconds", 20, 5, 120)).min(600);
        let image =
            self.settings.get("helperImage").and_then(Value::as_str).map(str::trim).filter(|image| !image.is_empty()).unwrap_or(image::DEFAULT).to_owned();
        if !image::is_reference(&image) {
            return Err(format!(
                "the setting helperImage ({image:?}) is not an image reference such as {}: fix it in the Docker plugin's settings",
                image::DEFAULT
            ));
        }
        let targets = self.targets(program, &project)?;
        to_value(self.jobs.scan(self.host.as_mut(), program, &image, &project, targets, seconds))
    }

    /// The running containers of `project` with their process ids and addresses.
    fn targets(&mut self, program: &str, project: &str) -> Result<Vec<Target>, String> {
        let images = self.images();
        let (containers, _) = containers::project_containers(self.host.as_mut(), program, &images)?;
        let running: Vec<&Container> = containers.iter().filter(|c| c.compose_project == project && c.state == "running").collect();
        if running.is_empty() {
            return Ok(Vec::new());
        }
        let mut args = vec!["inspect", "--format", "{{.Id}} {{.State.Pid}}{{range .NetworkSettings.Networks}} {{.IPAddress}}{{end}}"];
        args.extend(running.iter().map(|container| container.id.as_str()));
        let stdout = engine::run(self.host.as_mut(), program, &args, None, CONFIG_TIMEOUT_MS).map_err(|error| error.message().to_owned())?;
        Ok(stdout
            .lines()
            .filter_map(|line| {
                let mut words = line.split_whitespace();
                let id = words.next()?.to_owned();
                let pid = words.next()?.parse().ok()?;
                let service = running.iter().find(|container| container.id == id || id.starts_with(&container.id))?.service.clone();
                Some(Target { id, service, pid, addresses: words.map(str::to_owned).collect() })
            })
            .collect())
    }

    /// Which services of a compose project talk to which: the configuration's links, and those
    /// the last scan saw. An engine that cannot list the containers answers as it does `containers`
    /// (the same kept answer, unless `fresh`).
    fn connections(&mut self, program: &str, project: Option<String>, fresh: bool) -> Value {
        let images = self.images();
        let listed = self.probe.list(self.host.as_mut(), program, &images, Listing::Project, fresh);
        let containers = match listed.containers {
            containers::Containers::Available { containers } => containers,
            other => return json!(other),
        };
        let projects: BTreeSet<String> = containers.iter().map(|c| c.compose_project.clone()).filter(|p| !p.is_empty()).collect();
        let Some(project) = project.filter(|p| projects.contains(p)).or_else(|| projects.iter().next().cloned()) else {
            return json!({ "state": "available", "projects": [], "project": null, "services": [], "links": [],
                "notes": ["No compose project of this workspace has containers: bring a compose file's services up first."] });
        };
        let mine: Vec<&Container> = containers.iter().filter(|c| c.compose_project == project).collect();
        let mut notes = Vec::new();
        let mut config = configured::Configuration::default();
        if let Some(first) = mine.first() {
            let cwd = listed.workspace.as_deref().and_then(|ws| containers::in_component(ws, &first.working_dir));
            match self.config_files(listed.workspace.as_deref(), &first.config_files) {
                Ok(files) => {
                    let mut args: Vec<String> = vec!["compose".into(), "-p".into(), project.clone()];
                    for file in files {
                        args.push("-f".into());
                        args.push(format!("${{workspace}}/{file}"));
                    }
                    args.extend(["config".into(), "--format".into(), "json".into()]);
                    let args: Vec<&str> = args.iter().map(String::as_str).collect();
                    match engine::run(self.host.as_mut(), program, &args, cwd.as_deref(), CONFIG_TIMEOUT_MS)
                        .map_err(|e| e.message().to_owned())
                        .and_then(|json| configured::parse(&json))
                    {
                        Ok(parsed) => config = parsed,
                        Err(message) => notes.push(format!("The compose configuration could not be read, so only the scan's links are shown: {message}")),
                    }
                }
                Err(message) => notes.push(format!("The compose configuration is not read, so only the scan's links are shown: {message}")),
            }
        }
        let mut names: BTreeSet<String> = config.services.iter().map(|(name, _)| name.clone()).collect();
        names.extend(mine.iter().map(|c| c.service.clone()).filter(|s| !s.is_empty()));
        let services: Vec<Value> = names
            .iter()
            .map(|name| {
                let container = mine.iter().find(|c| &c.service == name);
                let image = config.services.iter().find(|(n, _)| n == name).and_then(|(_, image)| image.clone()).or_else(|| container.map(|c| c.image.clone()));
                json!({ "name": name, "image": image, "state": container.map(|c| c.state.as_str()), "health": container.and_then(|c| c.health.clone()) })
            })
            .collect();
        let mut links: Vec<Link> = config.links;
        let scan = self.jobs.scans.get(&project);
        if let Some(scan) = scan {
            links.extend(scan.links().into_iter().map(|(from, to, port)| Link { from, to, source: Source::Observed, port: Some(port), keys: Vec::new() }));
        }
        json!({
            "state": "available",
            "projects": projects,
            "project": project,
            "services": services,
            "links": links,
            "notes": notes,
            "scan": scan,
        })
    }

    /// The compose files a project's label names (host paths), each as the Files listing has it
    /// (relative to the workspace): `compose config` runs outside the sandbox, so it is given
    /// only files the plugin may read. Any other refuses them all.
    fn config_files(&mut self, workspace: Option<&str>, labels: &[String]) -> Result<Vec<String>, String> {
        let workspace = workspace.ok_or("the workspace's folder is not known")?;
        let mut files = Vec::new();
        for label in labels {
            let inside = containers::in_component(workspace, label);
            let relative = inside.as_deref().and_then(|path| path.strip_prefix(crate::host::WORKSPACE)).map(|rest| rest.trim_start_matches('/'));
            match relative {
                Some(file) if self.is_compose_file(file) => files.push(file.to_owned()),
                _ => return Err(format!("its compose file {label} is not one of this workspace's compose files")),
            }
        }
        Ok(files)
    }

    /// Tells the person, in the bell, the engine going from answering to not (once per change, not
    /// per poll). Docker not set up (`missing`), or an engine found stopped at the first look, is
    /// a state the tab draws, not a failure: no notice. An action refused at once, or answered
    /// failed, is no notice either: only the tab calls them, and it tells that in its toast.
    fn tell(&mut self, method: &str, answer: &Result<Value, String>, out: &mut Outbox) {
        let state = match (method, answer) {
            ("containers", Ok(value)) => value.get("state").and_then(Value::as_str).map(str::to_owned),
            _ => None,
        };
        if let Some(state) = state {
            let was = self.engine_state.replace(state.clone());
            if state == "unavailable" && was.as_deref() == Some("available") {
                let message = answer.as_ref().ok().and_then(|v| v.get("message")).and_then(Value::as_str);
                self.notices.send(out, self.host.now_ms(), "The Docker engine is not answering", message);
            }
        }
    }

    /// Follows the jobs once: what the timer does.
    pub fn tick(&mut self) {
        let _ = self.ticked();
    }

    /// Follows the jobs once and brings the tray in line; answers the actions that failed now.
    fn ticked(&mut self) -> Vec<crate::actions::Action> {
        let failed = self.jobs.tick(self.host.as_mut());
        let program = self.program();
        self.shown.sync(&self.jobs, self.host.as_mut(), &program);
        failed
    }

    fn timer_for_jobs(&self, out: &mut Outbox) {
        if self.jobs.is_running() || self.shown.booting() {
            out.every(jobs::TIMER, jobs::TICK_MS);
        } else {
            out.stop_timer(jobs::TIMER);
        }
    }
}

impl Plugin for DockerPlugin {
    const NAME: &'static str = "docker";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SETTINGS: bool = true;

    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        let answer = self.call(method, params);
        if matches!(method, "up" | "scan" | "scanStop" | "start" | "stop" | "engineStart" | "engineStop") {
            self.timer_for_jobs(out);
        }
        self.tell(method, &answer, out);
        answer.map_err(|error| match error.strip_prefix("no-method:") {
            Some(method) => RpcError::no_method(method),
            None => RpcError::invalid_params(error),
        })
    }

    /// Follows the jobs. One that failed now ran in the background, maybe with the tab closed: it
    /// is told in the bell (`notices.rs`), and marked `noticed` when that went, so the tab, which
    /// reads it, does not tell it a second time; one whose notice Papote would drop is the tab's.
    fn timer(&mut self, id: &str, out: &mut Outbox) {
        if id == jobs::TIMER {
            let running: Vec<String> = self.jobs.ups.values().filter(|u| u.state == jobs::State::Running).map(|u| u.file.clone()).collect();
            let failed = self.ticked();
            let now = self.host.now_ms();
            for action in failed {
                let noticed = self.notices.send(out, now, action.kind.failed_title(), action.message.as_deref());
                if let Some(kept) = self.jobs.actions.last_mut(action.kind).filter(|kept| kept.started_at == action.started_at) {
                    kept.noticed = noticed;
                }
            }
            for up in self.jobs.ups.values_mut().filter(|u| u.state == jobs::State::Failed && running.contains(&u.file)) {
                up.noticed = self.notices.send(out, now, &format!("Bringing up {} failed", up.file), up.message.as_deref());
            }
            self.timer_for_jobs(out);
        }
    }

    fn settings(&mut self, values: &Value, _out: &mut Outbox) {
        self.settings = values.clone();
    }
}
