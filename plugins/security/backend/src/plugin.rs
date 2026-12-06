//! The plugin's part of the protocol (wiki: Plugin runtime › Protocol), on `papote-plugin-sdk`'s
//! [`Plugin`]: the four tools, and the runner timer `jobs` that polls the scanners while any runs
//! (`jobs.rs`). The tab's handlers come with slice S4 (wiki: Security plugin › Slices).

use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};

use crate::git::{Git, workspace_host_path};
use crate::host::Host;
use crate::jobs::{self, Jobs};
use crate::tools;

pub struct SecurityPlugin {
    host: Box<dyn Host>,
    /// The resolved settings, as the core sent them.
    pub settings: Value,
    /// The workspace folder's host path, once git has said it.
    workspace: Option<String>,
    /// How far the history has been read (`history.rs`).
    pub history: tools::History,
    /// The scanners running (`jobs.rs`).
    pub jobs: Jobs,
}

impl SecurityPlugin {
    pub fn new(host: Box<dyn Host>) -> Self {
        Self { host, settings: json!({}), workspace: None, history: tools::History::default(), jobs: Jobs::default() }
    }

    fn run_tool(&mut self, name: &str, arguments: &Value) -> Result<Value, String> {
        if !tools::NAMES.contains(&name) {
            return Err(format!("Unknown tool {name}."));
        }
        let workspace = match &self.workspace {
            Some(path) => path.clone(),
            None => {
                let path = workspace_host_path(self.host.as_mut())?;
                self.workspace = Some(path.clone());
                path
            }
        };
        let root = self.host.root();
        let mut git = Git::new(self.host.as_mut(), Some(workspace.clone()));
        tools::call(&mut git, &root, &workspace, &self.settings, &mut self.history, &mut self.jobs, name, arguments)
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

    /// Keeps the timer on while a job runs, and off once none does.
    fn timer_for_jobs(&self, out: &mut Outbox) {
        if self.jobs.is_busy() {
            out.every(jobs::TIMER, jobs::TICK_MS);
        } else {
            out.stop_timer(jobs::TIMER);
        }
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
        let answer = self.run_tool(call.name, call.arguments).map(|value| ToolResult::json(&value));
        if matches!(call.name, "scan" | "run_all" | "stop" | "prepare") {
            self.timer_for_jobs(out);
        }
        answer
    }

    /// The Security tab's calls (wiki: Security plugin › The tab): `findings` is `scan` (with
    /// `start` to run scanners); `allow` and `revoke` mark findings as the person, `By::Person`.
    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        let answer = match method {
            "findings" => self.run_tool("scan", params),
            "runAll" => self.run_tool("run_all", params),
            "stop" => self.run_tool("stop", params),
            "allow" => self.as_person(params, true),
            "revoke" => self.as_person(params, false),
            _ => return Err(RpcError::no_method(method)),
        };
        if matches!(method, "findings" | "runAll" | "stop") {
            self.timer_for_jobs(out);
        }
        answer.map_err(RpcError::invalid_params)
    }

    fn timer(&mut self, id: &str, out: &mut Outbox) {
        if id == jobs::TIMER {
            self.jobs.tick(self.host.as_mut());
            self.timer_for_jobs(out);
        }
    }

    fn settings(&mut self, values: &Value, _out: &mut Outbox) {
        self.settings = values.clone();
    }
}
