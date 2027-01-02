//! The QA plugin's handlers and tools, on `papote-plugin-sdk`. The wire contract is
//! `plugins/qa/shared/types.ts`. The views call `scenarios`, `saveScenario`, `deleteScenario`,
//! `moveScenario`, `createScenarioDir`, `renameScenarioDir`, `deleteScenarioDir`, `createRun`, `createBatch`, `attachConversation`, `dropRun`, `runs`, `findings`, `overview`, `evidence`,
//! `ignore`, `restore`, `markFixing`, `markFixed` and `runnerScripts` (the Runner's script names,
//! through QA's slot `qa.scripts`: [`crate::runner_scripts`]); the QA agent gets the tools `list_scenarios`,
//! `read_scenario`, `save_scenario`, `move_scenario`, `begin_run`, `add_finding`, `end_run`, `last_run`, `list_findings`,
//! `mark_fixed` and `read_batch`. A scenario is run by the agent `qa.tester`, in a conversation the tab starts with
//! the task `createRun` answers. After each change every open view of the plugin hears the event
//! [`CHANGED`] and reads again. The work is in [`crate::scenario_ops`], [`crate::run_ops`],
//! [`crate::ops`] and [`crate::evidence`].

use crate::prompt::Settings;
use crate::run_watch::{CALLER_META, Conversations, NoConversations};
use crate::runner_scripts::{NoSlots, Slots, runner_scripts};
use crate::store::Store;
use crate::worktree::Here;
use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};

/// The event every view hears after a change. No data: a view reads again.
pub const CHANGED: &str = "changed";
/// What the scenario tools say of where the files are.
const WHERE: &str = "Called from a conversation that works in its own Git worktree (.papote/work/<name>), the scenarios are that worktree's .papote/qa/scenarios/ first, then the main checkout's: the worktree's copy of a scenario wins. A run the QA tab started (the runId your task gives) plays the main checkout's copy, what the tab shows.";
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
    /// The settings a run's task is made of.
    pub(crate) settings: Settings,
    /// The core's conversations, to know whose turn is over ([`crate::run_watch`]).
    pub(crate) conversations: Box<dyn Conversations>,
    /// The core's `slot.call`, for the Runner's script names ([`crate::runner_scripts`]).
    pub(crate) slots: Box<dyn Slots>,
}

impl Qa {
    pub fn new(store: Store, sources: Sources) -> Qa {
        Qa {
            store,
            sources,
            keep_runs: DEFAULT_KEEP_RUNS,
            settings: Settings::default(),
            conversations: Box::new(NoConversations),
            slots: Box::new(NoSlots),
        }
    }

    /// With the core's conversations (`papote:plugin/conversation` in the component).
    pub fn with_conversations(mut self, conversations: Box<dyn Conversations>) -> Qa {
        self.conversations = conversations;
        self
    }

    /// With the core's `slot.call` (`papote:plugin/slots` in the component).
    pub fn with_slots(mut self, slots: Box<dyn Slots>) -> Qa {
        self.slots = slots;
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

fn text(what: &str) -> Value {
    json!({ "type": "string", "description": what })
}

const DIR_HELP: &str = "A folder, `/`-separated, at most 7 parts, each lower case letters, digits and `-` (`auth/login`); empty for the top.";

fn scenario_tools() -> [Value; 4] {
    [
        tool(
            "list_scenarios",
            &format!(
                "Lists the QA scenarios, by folder then name, compactly: each with its id, name, folder (dir, empty at the top), tags, Runner script, proposed and the result of its last run (last: null when it never ran), but not its goal, steps or expected result: read those with read_scenario. Answers {{ scenarios, problems, dirs }}: problems are the scenario files that could not be read; dirs are all the folders, the empty ones too. A scenario's id is its folder and its name made a slug (`auth/login/sign-in`). Look at it before you propose a new scenario. {WHERE}"
            ),
            json!({}),
            &[],
        ),
        tool(
            "read_scenario",
            &format!(
                "Reads one QA scenario whole: name, dir, tags, script, proposed, goal, steps, expected, its last run, and folder, where the text was read (the worktree, .papote/work/<name>, or . for the main checkout). Call it before you play a scenario, and play exactly its steps: list_scenarios does not give them. Read scenarios with this tool, never with files.read. When you play the scenario for a run, give that run's runId: the text is then the one the run plays, the main checkout's for a run the QA tab started (even from your worktree), and a runId of another scenario is refused. {WHERE} A scenario too long for one answer (or any, given from) comes in parts of its file's text: {{ id, name, script, text, from, next, length, version, folder }}; call it again with from set to next until next is null, and join the texts before you play it. When version changes between two parts, the scenario was edited meanwhile: drop the texts and read it again from 0. Refused with a clear error when no scenario has the id."
            ),
            json!({
                "id": text("The scenario's id, as list_scenarios gives it (`auth/login/sign-in`)."),
                "runId": text("The run you play it for (your task's runId, or begin_run's): its scenario must be this id."),
                "from": { "type": "integer", "minimum": 0, "description": "The character of the file's text to start the part at: the next of the part before; 0 for the first." },
            }),
            &["id"],
        ),
        tool(
            "save_scenario",
            "Proposes a new QA scenario, written as a file the person reviews (it is marked as proposed by the agent until they save it). From a conversation that works in its own Git worktree, the file is written in that worktree's .papote/qa/scenarios/, so it goes with the branch, never in the main checkout; otherwise in the main checkout's. Its id is its folder (dir) and its name made a slug; a name whose id already exists, in the worktree or in the main checkout, is refused: it never overwrites. Answers the scenario, with file (its path, relative to the workspace folder) and folder (the worktree, .papote/work/<name>, or . for the main checkout).",
            json!({
                "dir": text(DIR_HELP),
                "name": text("The scenario's name, 1 to 120 characters, one line."),
                "script": text("The Runner script that serves the app (runner.list_scripts), up to 60 characters."),
                "tags": { "type": "array", "maxItems": 10, "items": { "type": "string", "minLength": 1, "maxLength": 30 }, "description": "Short labels, at most 10." },
                "goal": text("What the scenario checks, up to 4000 characters."),
                "steps": { "type": "array", "maxItems": 50, "items": { "type": "string", "maxLength": 500 }, "description": "What to do, one step each, at most 50." },
                "expected": text("What should happen at the end, up to 4000 characters."),
            }),
            &["name", "script", "goal", "steps", "expected"],
        ),
        tool(
            "move_scenario",
            "Moves a QA scenario to another folder and/or renames it. Give dir, name or both. Its id changes (the folder and the slug of the name), and its runs follow it. From a conversation that works in its own Git worktree, the worktree's copy moves, in that worktree's .papote/qa/scenarios/: a scenario only in the main checkout is refused, and the runs stay with the main checkout's scenario of the old id when there is one. Refused when a scenario already has the new id. Answers the scenario with its new id, file (its path, relative to the workspace folder) and folder (the worktree, or . for the main checkout).",
            json!({
                "id": text("The scenario's id, from list_scenarios."),
                "dir": text(DIR_HELP),
                "name": text("The new name, 1 to 120 characters, one line."),
            }),
            &["id"],
        ),
    ]
}

fn run_tools() -> [Value; 4] {
    [
        tool(
            "begin_run",
            "Begins a QA run. Call it first, before you look at anything. With runId (the pending run you were given in your task) it turns that run running; it is refused when that run is unknown or not pending. Such a run was started by the QA tab and plays the main checkout's copy of its scenario, what the tab shows, even from your worktree. Without a runId, for a QA pass the person asked for in chat, give scenario (a scenario's id, from list_scenarios): the run is created and begun in one call; from a conversation in its own Git worktree, the worktree's copy of the scenario wins, and the run keeps it (read_scenario with its runId reads that copy). The run itself is always kept in the main checkout's .papote/qa/runs/, with its evidence. Several runs may go at once. Answers { runId, scenario }: scenario is the scenario's full text (goal, steps, expected), to play exactly; for a scenario too long for one answer, scenario is instead a sentence telling to read it with read_scenario and this runId, in parts.",
            json!({
                "runId": text("The pending run's id, from your task."),
                "scenario": text("A scenario's id, to create a run of it and begin it, when you have no runId."),
                "branch": text("The branch you test."),
                "toCommit": text("The commit you test."),
                "target": text("What you run and look at: an address or a short description."),
            }),
            &["branch"],
        ),
        tool(
            "end_run",
            "Ends the run you began and answers it. state: done when you went through the scenario, stopped when a limit or the person stopped you, failed when you could not go on. Only a running run ends. summary: what you saw, in a few sentences. costMicros is what the run cost, in millionths of a US dollar, when you know it. Stop the Runner run you started before you call it.",
            json!({
                "runId": text("The run's id."),
                "state": { "enum": ["done", "stopped", "failed"] },
                "summary": text("What you saw and concluded, up to 4000 characters."),
                "costMicros": { "type": "integer", "minimum": 0 },
            }),
            &["runId", "state"],
        ),
        tool(
            "last_run",
            "Answers the newest run that was begun, of one scenario when you give it, or null when there is none. Take its toCommit as the start of your next comparison.",
            json!({ "scenario": text("A scenario's id.") }),
            &[],
        ),
        tool(
            "read_batch",
            "Reads the runs of a batch your task names, in the batch's order, a page at a time: { batch, total, from, scenarios: [{ position, runId, scenario, name, script, tags, state, note? }], next }. scenario is the scenario's id now (it follows a move or a rename), and name, script and tags are the main checkout's, what the tab started (read each scenario with read_scenario { id, runId }); a note says the scenario no longer exists. Call it again with from set to next until next is null: every scenario of the batch is to be run. A long name, script or tag ends in `…`; read_scenario gives it whole. Refused for an unknown batch or a from past its end.",
            json!({
                "batch": text("The batch's id, from your task (b…)."),
                "from": { "type": "integer", "minimum": 1, "description": "The position to start the page at: the next of the page before; 1 when left out." },
            }),
            &["batch"],
        ),
    ]
}

fn finding_tools() -> [Value; 3] {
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
    [
        tool(
            "add_finding",
            "Reports one problem you found in the run you began. Answers { id }; or { skipped: \"ignored\" } when the person already ignored the same problem; or { skipped: \"duplicate\", id, known: true } when it is already reported and still open (new or fixing): it is not stored twice, but your run is then marked as failing with it. So a known open problem that still happens IS reported: call add_finding with the same kind and exactly the same title as list_findings gives. ({ skipped: \"duplicate\", id } with no known: your run reported it already.) Report each problem once per run, in plain words. Give files, the source files the problem points at, when you know them. Evidence: attach the screenshot taken at that moment, saved with browser.screenshot saveTo .papote/qa/runs/<runId>/<name>.png (highlight the faulty element for a display issue), as { kind: screenshot, path: runs/<runId>/<name>.png }; add a short clip ({ kind: video }) for a problem that shows over time. A screenshot or video path must be in runs/<runId>/ and its file must exist, or the call is refused. A ui finding with no screenshot or video is refused; a bug or spec one is added with a `warning` in the answer. When the browser could not save files, give a log evidence whose caption says no screenshot could be saved (it holds \"no screenshot\"): it stands for the screenshot.",
            json!({
                "runId": text("The run's id."),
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
                "runId", "kind", "severity", "title", "expected", "actual", "steps",
            ],
        ),
        tool(
            "list_findings",
            "Lists the findings, newest first, optionally only those in one state. Look at them before you play: an open one (new, fixing) that still happens is reported again with add_finding, same kind and exactly the same title, so your run is marked as failing with it (it is not stored twice); one that no longer happens is marked fixed with mark_fixed; an ignored one is not reported.",
            json!({ "state": { "enum": ["new", "fixing", "fixed", "ignored"] } }),
            &[],
        ),
        tool(
            "mark_fixed",
            "Marks a finding fixed, because a later run rechecked it and it no longer happens. Call it only after you re-ran the finding's steps in this run and the problem did not appear. Works on a finding in state new or fixing; an ignored or an already fixed finding is refused. Answers the finding.",
            json!({
                "id": text("The finding's id, from list_findings."),
                "runId": text("The run that rechecked it: your running run."),
            }),
            &["id", "runId"],
        ),
    ]
}

impl Plugin for Qa {
    const NAME: &'static str = "qa";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SETTINGS: bool = true;

    fn settings(&mut self, values: &Value, _out: &mut Outbox) {
        self.keep_runs = values
            .get("keepRuns")
            .and_then(Value::as_u64)
            .map_or(DEFAULT_KEEP_RUNS, |n| n.clamp(1, 200) as usize);
        self.settings = Settings::from_values(values);
    }

    fn tools(&self) -> Value {
        let [list, read, save, mv] = scenario_tools();
        let [begin, end, last, batch] = run_tools();
        let [add, findings, fixed] = finding_tools();
        json!([
            list, read, save, mv, begin, add, end, last, findings, fixed, batch
        ])
    }

    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        let args = call.arguments;
        // Where the scenarios are for this call: the host's word, never an argument. The worktree
        // is found only by the tools that use it.
        let here = Here {
            meta: call.meta,
            work: self.work_dir(),
        };
        let answer = match call.name {
            "list_scenarios" => self.list_scenarios_tool(args, here.worktree()?.as_ref())?,
            "read_scenario" => self.read_scenario(args, &here)?,
            "move_scenario" => self.move_scenario_tool(args, here.worktree()?.as_ref(), out)?,
            "save_scenario" => self.save_scenario_tool(args, here.worktree()?.as_ref(), out)?,
            "begin_run" => self.begin_run(args, &call.meta[CALLER_META], &here, out)?,
            "add_finding" => self.add_finding(args, out)?,
            "end_run" => self.end_run(args, out)?,
            "last_run" => self.last_run(args)?,
            "list_findings" => self.list_findings(args)?,
            "mark_fixed" => self.mark_fixed_in_run(args, out)?,
            "read_batch" => self.read_batch(args)?,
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
        match method {
            "scenarios" => self.scenarios(params),
            "saveScenario" => self.save_scenario_handler(params, out),
            "deleteScenario" => self.delete_scenario(params, out),
            "moveScenario" => self.move_scenario(params, out),
            "createScenarioDir" => self.create_scenario_dir(params, out),
            "renameScenarioDir" => self.rename_scenario_dir(params, out),
            "deleteScenarioDir" => self.delete_scenario_dir(params, out),
            "createRun" => self.create_run(params, out),
            "createBatch" => self.create_batch(params, out),
            "attachConversation" => self.attach_conversation(params, out),
            "dropRun" => self.drop_run(params, out),
            "runs" => self.runs(params),
            "overview" => self.overview(params),
            "evidence" => self.evidence(params),
            "findings" => self.findings(params),
            "ignore" => self.ignore(params, out),
            "restore" => self.restore(params, out),
            "markFixing" => self.mark_fixing(params, out),
            "markFixed" => self.mark_fixed(params, out),
            "runnerScripts" => Ok(runner_scripts(self.slots.as_ref())),
            _ => return Err(RpcError::no_method(method)),
        }
        .map_err(RpcError::failed)
    }
}

#[cfg(test)]
#[path = "plugin_tests.rs"]
mod tests;
