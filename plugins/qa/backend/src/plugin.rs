//! The QA plugin's handlers and tools, on `papote-plugin-sdk`. The views call `overview`, `runs`,
//! `findings`, `ignore`, `restore`, `markFixing` and `markFixed`, and, for the automation Run QA,
//! `automation` (`{ state, unavailable?, refused? }`) and `stopRun { runId? }` (`{ run,
//! stoppedAutomation }`); the QA agent gets the tools `begin_run`, `add_finding`, `end_run`,
//! `last_run`, `list_findings` and `mark_fixed`. After each change every open view of the plugin
//! hears the event [`CHANGED`] and reads again; the core's `automation.changed` is relayed as the
//! event `automation { states }`. The core calls `automation.current` and `automation.finished`.
//! The work is in [`crate::ops`] and [`crate::automate`].

use crate::automate::{Automations, NoCore, RETRY, Synced};
use crate::prompt::Settings;
use crate::store::Store;
use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};

/// The event every view hears after a change. No data: a view reads again.
pub const CHANGED: &str = "changed";
/// How many runs are kept when the setting `keepRuns` says nothing.
pub const DEFAULT_KEEP_RUNS: usize = 20;

/// What the backend gets from the outside: the clock and new ids (so tests can fix them).
pub struct Sources {
    /// Milliseconds since the epoch.
    pub now: Box<dyn Fn() -> u64>,
    /// A new finding's id.
    pub finding_id: Box<dyn FnMut() -> String>,
    /// The few characters after the start time in a run's id.
    pub run_suffix: Box<dyn FnMut() -> String>,
}

pub struct Qa {
    pub(crate) store: Store,
    pub(crate) sources: Sources,
    pub(crate) keep_runs: usize,
    /// The settings the automation's prompt is made of.
    pub(crate) settings: Settings,
    /// The core's `automation.*` requests; without one ([`NoCore`]) nothing is listed.
    pub(crate) automations: Box<dyn Automations>,
    pub(crate) synced: Synced,
}

impl Qa {
    pub fn new(store: Store, sources: Sources) -> Qa {
        Qa {
            store,
            sources,
            keep_runs: DEFAULT_KEEP_RUNS,
            settings: Settings::default(),
            automations: Box::new(NoCore),
            synced: Synced::default(),
        }
    }

    /// With the core's automations (`papote:plugin/automation` in the component).
    pub fn with_automations(mut self, automations: Box<dyn Automations>) -> Qa {
        self.automations = automations;
        self
    }
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        },
    })
}

impl Plugin for Qa {
    const NAME: &'static str = "qa";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SETTINGS: bool = true;

    /// A setting that changes the automation's entry lists it again.
    fn settings(&mut self, values: &Value, out: &mut Outbox) {
        self.keep_runs = values
            .get("keepRuns")
            .and_then(Value::as_u64)
            .map_or(DEFAULT_KEEP_RUNS, |n| n.clamp(1, 200) as usize);
        self.settings = Settings::from_values(values);
        self.sync(out);
    }

    fn notification(&mut self, method: &str, params: &Value, out: &mut Outbox) {
        self.start(out);
        if method == "automation.changed" {
            self.relay_changed(params, out);
        }
    }

    fn timer(&mut self, id: &str, out: &mut Outbox) {
        self.start(out);
        if id == RETRY {
            self.retry(out);
        }
    }

    fn tools(&self) -> Value {
        let text = |what: &str| json!({ "type": "string", "description": what });
        let evidence = json!({
            "type": "array",
            "maxItems": 20,
            "description": "What shows the problem. A screenshot or a video is a file you saved under .papote/qa/ (give its path relative to that folder, such as runs/<runId>/home.png); a log is its text.",
            "items": {
                "type": "object",
                "properties": {
                    "kind": { "enum": ["screenshot", "video", "log"] },
                    "path": text("The file, relative to .papote/qa/, never absolute and never with `..`."),
                    "caption": text("One line saying what it shows."),
                    "text": text("The log's text."),
                },
                "required": ["kind"],
                "additionalProperties": false,
            },
        });
        json!([
            tool(
                "begin_run",
                "Starts a QA run and answers its runId. Call it once, before you look at anything. It is refused while an earlier run is still running: end that one with end_run first.",
                json!({
                    "branch": text("The branch you test."),
                    "fromCommit": text("The commit your comparison starts from (the toCommit of last_run)."),
                    "toCommit": text("The commit you test."),
                    "commits": { "type": "array", "description": "The commits between the two, as you list them (text or small objects)." },
                    "target": text("What you run and look at: an address or a short description."),
                    "instances": { "type": "integer", "minimum": 1, "maximum": 4, "description": "How many copies of the app you run at once." },
                }),
                &["branch", "target", "instances"],
            ),
            tool(
                "add_finding",
                "Reports one problem you found in the run. Answers { id }; or { skipped: \"ignored\" } when the person already ignored the same problem, or { skipped: \"duplicate\", id } when it is already reported and still open. Report each problem once, in plain words. Give files, the source files the problem points at, when you know them.",
                json!({
                    "runId": text("The run's id, from begin_run."),
                    "kind": { "enum": ["bug", "spec", "ui"], "description": "bug: something broken. spec: the app differs from its spec. ui: something looks or feels wrong." },
                    "severity": { "enum": ["high", "medium", "low"] },
                    "title": text("A short title, at most 200 characters. The same problem keeps the same title."),
                    "expected": text("What should happen."),
                    "actual": text("What happens."),
                    "steps": { "type": "array", "items": { "type": "string" }, "maxItems": 50, "description": "The steps that lead to it, one text each." },
                    "specPage": text("The wiki page that says what should happen, if any."),
                    "evidence": evidence,
                    "files": { "type": "array", "maxItems": 20, "items": { "type": "string", "minLength": 1, "maxLength": 300 }, "description": "The source files the problem points at (where the bug is, or the code of the screen), relative to the workspace, never absolute and never with `..`. At most 20. They help whoever fixes it." },
                }),
                &[
                    "runId", "kind", "severity", "title", "expected", "actual", "steps"
                ],
            ),
            tool(
                "end_run",
                "Ends the run and answers it. state: done when you finished, stopped when a limit or the person stopped you, failed when you could not go on. costMicros is what the run cost, in millionths of a US dollar.",
                json!({
                    "runId": text("The run's id."),
                    "state": { "enum": ["done", "stopped", "failed"] },
                    "costMicros": { "type": "integer", "minimum": 0 },
                }),
                &["runId", "state"],
            ),
            tool(
                "last_run",
                "Answers the newest run, or null when there is none. Take its toCommit as the start of your next comparison.",
                json!({}),
                &[],
            ),
            tool(
                "list_findings",
                "Lists the findings, newest first, optionally only those in one state. Look at them before you report, to avoid repeating what is known.",
                json!({ "state": { "enum": ["new", "fixing", "fixed", "ignored"] } }),
                &[],
            ),
            tool(
                "mark_fixed",
                "Marks a finding fixed, because a later run rechecked it and it no longer happens. Call it only after you re-ran the finding's steps in this run and the problem did not appear. Works on a finding in state new or fixing; an ignored or an already fixed finding is refused. Answers the finding.",
                json!({
                    "id": text("The finding's id, from list_findings."),
                    "runId": text("The run that rechecked it: your running run, from begin_run."),
                }),
                &["id", "runId"],
            ),
        ])
    }

    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        self.start(out);
        let args = call.arguments;
        let answer = match call.name {
            "begin_run" => self.begin_run(args, out)?,
            "add_finding" => self.add_finding(args, out)?,
            "end_run" => self.end_run(args, out)?,
            "last_run" => self.last_run(args)?,
            "list_findings" => self.list_findings(args)?,
            "mark_fixed" => self.mark_fixed_in_run(args, out)?,
            other => return Err(format!("Unknown tool {other}.")),
        };
        Ok(ToolResult::json(&answer))
    }

    fn handle(
        &mut self,
        method: &str,
        params: &Value,
        out: &mut Outbox,
    ) -> Result<Value, RpcError> {
        self.start(out);
        match method {
            "automation" => self.automation_view(params, out),
            "stopRun" => self.stop_run(params, out),
            "automation.current" => self.current(params),
            "automation.finished" => self.finished(params, out),
            "overview" => self.overview(params),
            "runs" => self.runs(params),
            "findings" => self.findings(params),
            "ignore" => self.ignore(params, out),
            "restore" => self.restore(params, out),
            "markFixing" => self.mark_fixing(params, out),
            "markFixed" => self.mark_fixed(params, out),
            _ => return Err(RpcError::no_method(method)),
        }
        .map_err(RpcError::failed)
    }
}

#[cfg(test)]
#[path = "plugin_tests.rs"]
mod tests;
