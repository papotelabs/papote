//! The plugin's part of the protocol (wiki: Plugin runtime › Protocol), on `papote-plugin-sdk`'s
//! [`Plugin`]: the eight tools (`tools.rs`), the tab's handlers (`tab.rs`), the Dashboard panel's
//! `summary` and its view event `findings.changed` (`panel.rs`), and the runner timer
//! `jobs`, on while a scanner runs or waits, or the tab's checks are under way: each tick polls the
//! scanners (`jobs.rs`), starts the queued ones, and runs a slice of the checks (`checks.rs`).

use std::time::{Duration, Instant};

use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};

use crate::checks::Checks;
use crate::git::{Git, open_repo, workspace_host_path};
use crate::host::Host;
use crate::jobs::{self, Jobs, Scope};
use crate::tools::{self, Cx};
use crate::{panel, tab};

/// A tick starts queued scanners, or begins a slice of checks, only this long after it began: the
/// polls before may have taken a while, and a tick has the handler's 15 s.
const TICK_WORK: Duration = Duration::from_secs(3);
/// A tick runs steps of the checks, or reads the history, until this long after it began.
const TICK_READ: Duration = Duration::from_secs(8);
/// Every git command of a tick, or of a handler, ends by this long after it began, its own time
/// limit lowered to what is left: well before the runner's 15 s, past which the component is
/// restarted (killing the scanners) and the work is lost.
const CALL_LIMIT: Duration = Duration::from_secs(12);
/// Every git command of a tool call ends by this long after it began: a tool call has 120 s.
const TOOL_LIMIT: Duration = Duration::from_secs(110);

pub struct SecurityPlugin {
    host: Box<dyn Host>,
    /// The resolved settings, as the core sent them.
    pub settings: Value,
    /// The workspace folder's host path, once git has said it.
    workspace: Option<String>,
    /// The tab's checks and the history's state (`checks.rs`).
    pub checks: Checks,
    /// The scanners running (`jobs.rs`).
    pub jobs: Jobs,
    /// The last tick's opening of the repository ran out of time: the next tick tries once more.
    open_ran_out: bool,
}

impl SecurityPlugin {
    pub fn new(host: Box<dyn Host>) -> Self {
        Self { host, settings: json!({}), workspace: None, checks: Checks::default(), jobs: Jobs::default(), open_ran_out: false }
    }

    /// Runs `work` on a [`Cx`] over the workspace, learning its host path the first time; its git
    /// commands end by `deadline`.
    fn with_cx<T>(&mut self, deadline: Instant, work: impl FnOnce(&mut Cx) -> Result<T, String>) -> Result<T, String> {
        let workspace = match &self.workspace {
            Some(path) => path.clone(),
            None => {
                let path = workspace_host_path(self.host.as_mut(), deadline)?;
                self.workspace = Some(path.clone());
                path
            }
        };
        let root = self.host.root();
        let mut git = Git::new(self.host.as_mut(), Some(workspace.clone()));
        git.set_deadline(Some(deadline));
        let mut cx = Cx { git, root: &root, workspace: &workspace, settings: &self.settings, checks: &mut self.checks, jobs: &mut self.jobs };
        work(&mut cx)
    }

    /// A tool, as an agent calls it (`limit`: [`TOOL_LIMIT`]) or a handler (`CALL_LIMIT`).
    fn run_tool(&mut self, name: &str, arguments: &Value, limit: Duration) -> Result<Value, String> {
        if !tools::NAMES.contains(&name) {
            return Err(format!("Unknown tool {name}."));
        }
        self.with_cx(Instant::now() + limit, |cx| tools::call(cx, name, arguments))
    }

    /// A mark made, or taken back, from the tab: the person's.
    fn as_person(&mut self, params: &Value, allow: bool) -> Result<Value, String> {
        let root = self.host.root();
        let params = if params.is_null() { json!({}) } else { params.clone() };
        let answer = if allow {
            let marking = serde_json::from_value(params).map_err(|error| format!("invalid arguments: {error}"))?;
            crate::allowlist::allow(&root, marking, crate::report::By::Person)?
        } else {
            let unmarking = serde_json::from_value(params).map_err(|error| format!("invalid arguments: {error}"))?;
            crate::allowlist::revoke(&root, unmarking)?
        };
        serde_json::to_value(answer).map_err(|error| error.to_string())
    }

    /// What the Dashboard panel's view event follows: the scanners running or queued, the image's
    /// build, and the checks' work and last end. A change sends [`panel::EVENT`].
    fn activity(&self) -> Value {
        let running: Vec<&str> = self.jobs.running_scanners().iter().map(|s| s.id()).collect();
        let image = self.jobs.image_status().map(|image| image["state"].clone());
        json!([running, image, self.checks.is_busy(), self.checks.finished_at()])
    }

    /// Tells the plugin's open views (the Dashboard panel) that what they show may have changed.
    fn tell_views(out: &mut Outbox, why: &str) {
        out.event(panel::EVENT, json!({ "why": why }));
    }

    /// Tells the views when the activity changed since `before`.
    fn tell_if_changed(&self, before: &Value, out: &mut Outbox) {
        if self.activity() != *before {
            Self::tell_views(out, "scans");
        }
    }

    /// Whether the timer has work: a scanner runs or waits, or the checks are under way.
    fn busy(&self) -> bool {
        self.jobs.is_busy() || self.checks.is_busy()
    }

    /// Keeps the timer on while there is work, and off once there is none.
    fn timer_for_jobs(&self, out: &mut Outbox) {
        if self.busy() {
            out.every(jobs::TIMER, jobs::TICK_MS);
        } else {
            out.stop_timer(jobs::TIMER);
        }
    }

    /// A tick's work past the polls: starts the queued scanners, then a slice of the checks, while
    /// the tick's time allows; every git command ends by [`CALL_LIMIT`] after `began`. A repository
    /// that cannot be read drops the work, saying why; opening it running out of time is tried
    /// once more at the next tick first.
    fn work(&mut self, began: Instant) {
        let outcome = self.with_cx(began + CALL_LIMIT, |cx| {
            let opened = open_repo(&mut cx.git, cx.workspace).and_then(|repo| cx.git.check_config().map(|()| repo));
            let repo = match opened {
                Ok(repo) => repo,
                Err(why) => return Ok(Some((why, cx.git.take_timeout()))),
            };
            let store = jobs::store_dir(cx.root, &repo);
            cx.jobs.sweep(&store);
            let scope = Scope { repo: &repo, root: cx.root, workspace: cx.workspace, store: &store, settings: cx.settings };
            cx.jobs.start_queued(&mut cx.git, &scope, began + TICK_WORK);
            cx.jobs.advance(cx.git.host_mut());
            if Instant::now() < began + TICK_WORK {
                cx.checks.tick(&mut cx.git, cx.root, &repo, &store, began + TICK_READ);
            }
            Ok(None)
        });
        let (why, ran_out) = match outcome {
            Ok(None) => {
                self.open_ran_out = false;
                return;
            }
            Ok(Some(failure)) => failure,
            Err(why) => (why, None),
        };
        if ran_out.is_some() && !std::mem::replace(&mut self.open_ran_out, true) {
            return;
        }
        self.open_ran_out = false;
        let why = if ran_out.is_some() { format!("{why}, twice in a row: the repository was not checked") } else { why };
        self.jobs.fail_queued(&why);
        self.checks.fail(&why);
    }
}

impl Plugin for SecurityPlugin {
    const NAME: &'static str = "security";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SETTINGS: bool = true;

    fn tools(&self) -> Value {
        tools::tools()
    }

    /// A tool's failure is a result with `isError`.
    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        let before = self.activity();
        let answer = self.run_tool(call.name, call.arguments, TOOL_LIMIT);
        if matches!(call.name, "scan" | "run_all" | "stop" | "prepare") {
            self.timer_for_jobs(out);
        }
        match call.name {
            // A scan ran the checks and read the history: its findings may differ.
            "scan" | "run_all" if answer.is_ok() => Self::tell_views(out, "scans"),
            "allow" | "revoke" if answer.is_ok() => Self::tell_views(out, "allowlist"),
            _ => self.tell_if_changed(&before, out),
        }
        answer.map(|value| ToolResult::json(&value))
    }

    /// The Security tab's calls (wiki: Security plugin › The tab): `findings` and `runAll` answer
    /// what is kept and queue the work for the timer, `scans` the states alone (`tab.rs`); `allow`
    /// and `revoke` mark findings as the person, `By::Person`. The Dashboard panel's: `summary`
    /// (`panel.rs`), which starts nothing.
    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        let before = self.activity();
        let deadline = Instant::now() + CALL_LIMIT;
        let answer = match method {
            "findings" => self.with_cx(deadline, |cx| tab::findings(cx, params)),
            "runAll" => {
                let mut params = if params.is_object() { params.clone() } else { json!({}) };
                params["all"] = json!(true);
                self.with_cx(deadline, |cx| tab::findings(cx, &params))
            }
            "scans" => self.with_cx(deadline, tab::scans),
            "summary" => self.with_cx(deadline, panel::summary),
            "stop" => self.run_tool("stop", params, CALL_LIMIT),
            "allow" => self.as_person(params, true),
            "revoke" => self.as_person(params, false),
            _ => return Err(RpcError::no_method(method)),
        };
        if matches!(method, "findings" | "runAll" | "stop") {
            self.timer_for_jobs(out);
        }
        if matches!(method, "allow" | "revoke") && answer.is_ok() {
            Self::tell_views(out, "allowlist");
        } else {
            self.tell_if_changed(&before, out);
        }
        answer.map_err(RpcError::invalid_params)
    }

    fn timer(&mut self, id: &str, out: &mut Outbox) {
        if id == jobs::TIMER {
            let before = self.activity();
            let began = Instant::now();
            self.jobs.tick(self.host.as_mut());
            if self.jobs.has_queued() || self.checks.is_busy() {
                self.work(began);
            }
            self.timer_for_jobs(out);
            self.tell_if_changed(&before, out);
        }
    }

    /// A scanner turned on or off changes what the panel says.
    fn settings(&mut self, values: &Value, out: &mut Outbox) {
        let changed = self.settings != *values;
        self.settings = values.clone();
        if changed {
            Self::tell_views(out, "scans");
        }
    }
}
