//! What the agents' tools do (wiki: Runner plugin, Agent tools; schemas in [`crate::tools`]).
//! Each is a call of an agent's conversation: the core takes the owner from it, holds a start,
//! a restart and a stop of another's run under the conversation's approval mode, and refuses a
//! start when the person turned agents' starts off. The plugin keeps its own gate: a script
//! whose digest the person did not approve never reaches the core.
//!
//! **Saving never approves.** `save_script` writes the file and notes the save as an agent's
//! ([`crate::approval::Approvals::saved_by_agent`]), which allows nothing and takes back what the
//! person had allowed under that name. `ask_allow` only shows the person the `allow` card;
//! `allow_script`, judged by the workspace's approval level at each call, is the one tool that
//! records an approval, as an agent's (`plugin_allow.rs`). A tool's failure is its result with
//! `isError`.

use super::{Runner, SCRIPTS_CHANGED, is_live, is_of, now_ms, script_from};
use crate::approval::State;
use crate::core::{RUN_API, ask};
use crate::file::{Entry, SHOWN};
use crate::logtext::{Pattern, fence, last_within};
use crate::script::key_of;
use crate::tools::{self, WAIT_DEFAULT_S, WAIT_LINES, WAIT_MAX_S};
use papote_plugin_sdk::{Args, Outbox, ToolCall, ToolResult};
use serde_json::{Map, Value, json};

/// The `_meta` key a tool call names its conversation by, `{ id, title }`, beside
/// `papote/workingFolder` and `papote/workspaceFolder`; for display only. A call without it is noted with no conversation.
pub const CONVERSATION_META: &str = "papote/conversation";

impl Runner {
    /// Runs tool `call`.
    pub fn tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> ToolResult {
        self.pump.arm(out);
        let known = tools::arguments(call.name);
        if !tools::NAMES.contains(&call.name) {
            return ToolResult::error(format!("Unknown tool {}.", call.name));
        }
        let args = Args::new(call.arguments);
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        if let Err(why) = args.only_for(&known, call.name) {
            return ToolResult::error(why);
        }
        let done = match call.name {
            "list_scripts" => self.list_scripts(),
            "save_script" => self.save_script(call.arguments, call.meta, out),
            "start" | "restart" => self.start_tool(&args, call.name == "restart", call.meta, out),
            "stop" => self.stop_tool(&args),
            "delete_script" => self.delete_script(&args, out),
            "ask_allow" => self.ask_allow(&args),
            "allow_script" => self.allow_script(&args, call.meta, out),
            "list_runs" => self.list_runs(&args),
            _ => self.read_run(&args, out),
        };
        done.unwrap_or_else(ToolResult::error)
    }

    fn list_scripts(&mut self) -> Result<ToolResult, String> {
        let all = self.scripts().map_err(|e| e.message)?;
        let scripts: Vec<Value> = all["scripts"].as_array().map(Vec::as_slice).unwrap_or_default().iter().map(for_agent).collect();
        let mut file = json!({ "state": all["file"]["state"], "path": SHOWN });
        if !all["file"]["problem"].is_null() {
            file["problem"] = all["file"]["problem"].clone();
        }
        Ok(ToolResult::json(&json!({ "file": file, "scripts": scripts })))
    }

    fn save_script(&mut self, arguments: &Value, meta: &Value, out: &mut Outbox) -> Result<ToolResult, String> {
        let script = script_from(arguments)?;
        let (mut scripts, _) = self.writable().map_err(|e| e.message)?;
        let entry = Entry { raw: script.to_value(), script: Ok(script.clone()) };
        let replaced = match scripts.index_of(&script.name) {
            Some(i) => {
                scripts.entries[i] = entry;
                true
            }
            None => {
                scripts.entries.push(entry);
                false
            }
        };
        let conversation = &meta[CONVERSATION_META];
        let (id, title) = (conversation["id"].as_str(), conversation["title"].as_str());
        // The note first: it takes back the person's approval, so no failure after it leaves the
        // agent's line allowed (the very line they allowed, written again, would be). When the
        // file is not written, the approval is put back as it was.
        let before = self.approvals.saved_by_agent(&script, id, title, now_ms())?;
        let version = match self.file.save(&scripts) {
            Ok(version) => version,
            Err(why) => {
                let name = &script.name;
                return Err(match self.approvals.put_back(name, before) {
                    Ok(()) => format!("{name} was not saved: {why}"),
                    Err(also) => format!(
                        "{name} was not saved: {why}. Its approval, taken back first, could not be put back ({also}), so it needs the person's OK again."
                    ),
                });
            }
        };
        out.event(SCRIPTS_CHANGED, json!({ "version": version }));
        let line = script.line().unwrap_or_else(|| script.argv.join(" "));
        let body = format!("An agent saved {}: {line}. It runs only once you choose Allow in the Runner tab.", script.name);
        out.notice(&format!("{} needs your OK", script.name), Some(&body));
        let (runs, _) = self.all_runs();
        let running = runs.iter().any(|r| is_live(r) && is_of(r, &script.key()));
        let mut said = format!(
            "{} {}: `{line}` in {}. It needs the person's OK before it can run: call ask_allow to show them a card with Allow, or tell them to open {} in the Runner tab and choose Allow.",
            if replaced { "Replaced" } else { "Saved" },
            script.name,
            script.cwd.as_deref().unwrap_or("the workspace folder"),
            script.name
        );
        if script.worktree {
            said.push_str(
                " It is marked worktree: an agent working in a folder of its own inside the workspace that starts it runs it there, as a run of its own.",
            );
        }
        if running {
            said.push_str(" Its live run keeps the line it started with until it is restarted.");
        }
        Ok(ToolResult::text(said))
    }

    /// Removes a script and its approval record. Refused when it does not exist or has a live
    /// run: it never stops one.
    fn delete_script(&mut self, args: &Args<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        let name = args.string("name")?;
        let (scripts, _) = self.writable().map_err(|e| e.message)?;
        let i = scripts.index_of(name).ok_or_else(|| format!("There is no script {name} in {SHOWN}: list_scripts gives the names."))?;
        let key = key_of(name);
        let runs = self.runs()?;
        let mine: Vec<&Value> = runs.iter().filter(|r| is_of(r, &key)).collect();
        if let Some(live) = mine.iter().find(|r| is_live(r)) {
            let id = live["id"].as_str().unwrap_or_default();
            return Err(format!("{name} was not deleted: it has a live run {id}. Stop the run first (stop with run {id}), then delete the script."));
        }
        self.remove_script(scripts, i, name, &mine, out)?;
        Ok(ToolResult::text(format!("Deleted {name} from {SHOWN}, with its approval record.")))
    }

    /// `start` or `restart`, then the wait when asked. A `worktree` script runs in the working
    /// folder the call's `meta` names when it is inside the workspace ([`Runner::placed`]).
    fn start_tool(&mut self, args: &Args<'_>, restart: bool, meta: &Value, out: &mut Outbox) -> Result<ToolResult, String> {
        let name = args.string("name")?;
        let timeout = args.opt_int("timeoutS", 1..=WAIT_MAX_S)?;
        let until = args.opt_string("until")?.map(Pattern::parse).transpose()?;
        let wait = args.opt_bool("wait")?.unwrap_or(false) || timeout.is_some() || until.is_some();
        let scripts = self.readable().map_err(|e| e.message)?;
        let script = self.valid(&scripts, name).map_err(|e| e.message)?;
        if let State::NeedsOk { .. } = self.approvals.state(&script) {
            let entry =
                scripts.index_of(name).map(|i| scripts.entries[i].clone()).unwrap_or_else(|| Entry { raw: script.to_value(), script: Ok(script.clone()) });
            return Ok(self.needs_ok(&entry, &script));
        }
        let run = self.start(name, restart, Some(meta)).map_err(|e| e.message)?;
        self.pump.track(self.core.as_mut(), &run, out);
        let mut answer = json!({ "run": brief(&run) });
        if wait {
            let id = run["id"].as_str().unwrap_or_default().to_owned();
            let seconds = timeout.unwrap_or(WAIT_DEFAULT_S);
            self.wait(&id, seconds, until.as_ref(), &mut answer, out)?;
        }
        Ok(ToolResult::json(&answer))
    }

    /// Waits on the run as `read_run` does ([`Runner::follow_log`]: the pump stores what it
    /// printed, the wait reads the stored log) until it ends, a line matches `until`, or `seconds`
    /// pass; fills `answer` with the run as it is then, how the wait ended and the last lines.
    fn wait(&mut self, id: &str, seconds: u64, until: Option<&Pattern>, answer: &mut Value, out: &mut Outbox) -> Result<(), String> {
        let stops = |l: &str| until.is_some_and(|p| p.matches(l));
        let f = self.follow_log(id, None, Some((&stops, std::time::Duration::from_secs(seconds))), out)?;
        answer["run"] = brief(&f.run);
        if let Some(line) = f.matched {
            answer["matched"] = json!(line);
        }
        let from = f.lines.len().saturating_sub(WAIT_LINES);
        let (shown, _) = last_within(&f.lines[from..], tools::MAX_CHARS_DEFAULT as usize);
        answer["waited"] = json!({ "until": f.reason.unwrap_or("timeout"), "lines": shown.len() });
        if let Some(d) = f.run["dropped"].as_u64().filter(|d| *d > 0) {
            answer["dropped"] = json!(d);
        }
        answer["text"] = json!(fence(&shown.join("\n")));
        Ok(())
    }

    fn stop_tool(&mut self, args: &Args<'_>) -> Result<ToolResult, String> {
        let run = args.string("run")?;
        if !crate::stored::is_run_id(run) {
            return Err(format!("{run} is not a run id: list_runs gives them (x_7)"));
        }
        let ended = ask(self.core.as_mut(), "run.stop", &json!({ "v": RUN_API, "run": run }))?;
        self.pump.note(&ended);
        Ok(ToolResult::json(&brief(&ended)))
    }

    fn list_runs(&mut self, args: &Args<'_>) -> Result<ToolResult, String> {
        let script = args.opt_string("script")?.map(key_of);
        let limit = args.opt_int("limit", 1..=200)?.unwrap_or(30) as usize;
        let (mut runs, problem) = self.all_runs();
        runs.retain(|r| script.as_ref().is_none_or(|k| r["script"].as_str().is_some_and(|s| &key_of(s) == k)));
        runs.sort_by_key(|r| (!is_live(r), std::cmp::Reverse(r["startedAt"].as_u64().unwrap_or(0))));
        let more = runs.len() > limit;
        let runs: Vec<Value> = runs.iter().take(limit).map(brief).collect();
        let mut answer = json!({ "runs": runs });
        if more {
            answer["more"] = json!(true);
        }
        if let Some(why) = problem {
            answer["problem"] = json!(format!("the live runs could not be read: {why}"));
        }
        Ok(ToolResult::json(&answer))
    }
}

/// A run as an agent reads it: `{ id, script, worktree?, state, pid?, startedAt, endedAt?,
/// exitCode?, stoppedBy?, owner }`, `owner` `person` or `{ agent: title }`, `worktree` the agent's
/// folder a worktree run ran in, relative to the workspace, `stoppedBy` set when Papote stopped
/// the run itself (`worktree-end`: its folder's conversation ended).
pub fn brief(run: &Value) -> Value {
    let mut b = Map::new();
    for key in ["id", "script", "worktree", "state", "pid", "startedAt", "endedAt", "exitCode", "stoppedBy"] {
        if !run[key].is_null() {
            b.insert(key.into(), run[key].clone());
        }
    }
    let owner = &run["owner"];
    let shown = match owner["kind"].as_str() {
        Some("agent") => json!({ "agent": owner["title"].as_str().unwrap_or("a conversation") }),
        _ => json!("person"),
    };
    b.insert("owner".into(), shown);
    if run["endedOnRestart"] == true {
        b.insert("endedOnRestart".into(), json!(true));
    }
    Value::Object(b)
}

/// A script of the tab's list as an agent reads it: `worktree: true` when an agent's start runs it
/// in its own folder, and `worktreeRuns`, its live runs in agents' folders, when it has any.
fn for_agent(s: &Value) -> Value {
    let mut v = json!({ "name": s["name"], "approval": s["approval"], "run": s["run"].as_object().map(|_| brief(&s["run"])) });
    if let Some(runs) = s["worktreeRuns"].as_array().filter(|r| !r.is_empty()) {
        v["worktreeRuns"] = json!(runs.iter().map(brief).collect::<Vec<_>>());
    }
    if s["worktree"] == true {
        v["worktree"] = json!(true);
    }
    if s["approval"] == "invalid" {
        v["problem"] = s["problem"].clone();
        return v;
    }
    v["command"] = s["line"].clone();
    v["cwd"] = s["cwd"].clone();
    v["env"] = s["env"].clone();
    v["digest"] = s["digest"].clone();
    let agent = |by: &Value| by["title"].as_str().map_or(json!(true), |t| json!(t));
    if s["approval"] == "needs-ok" {
        let declined = s["declined"] == true;
        v["needs"] = json!(if declined {
            "the person declined this line: do not ask again unless they say so"
        } else {
            "the person's Allow: ask_allow shows them a card with it"
        });
        if declined {
            v["declined"] = json!(true);
        }
        if !s["savedBy"].is_null() {
            v["savedByAgent"] = agent(&s["savedBy"]);
        }
    } else if s["allowedBy"].is_object() {
        v["allowedByAgent"] = agent(&s["allowedBy"]);
    }
    v
}
