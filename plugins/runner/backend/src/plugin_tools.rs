//! What the agents' tools do (wiki: Runner plugin, Agent tools; schemas in [`crate::tools`]).
//! Each is a call of an agent's conversation: the core takes the owner from it, holds a start,
//! a restart and a stop of another's run under the conversation's approval mode, and refuses a
//! start when the person turned agents' starts off. The plugin keeps its own gate: a script
//! whose digest the person did not approve never reaches the core.
//!
//! **No tool approves.** `save_script` writes the file and notes the save as an agent's
//! ([`crate::approval::Approvals::saved_by_agent`]), which allows nothing and takes back what the
//! person had allowed under that name. A tool's failure is its result with `isError`.

use super::{Runner, SCRIPTS_CHANGED, is_live, now_ms};
use crate::approval::State;
use crate::core::{RUN_API, ask};
use crate::file::{Entry, SHOWN};
use crate::logtext::{Pattern, Tail, fence, last_within};
use crate::script::{Script, key_of};
use crate::tools::{self, POLL, WAIT_DEFAULT_S, WAIT_LINES, WAIT_MAX_S};
use papote_plugin_sdk::{Args, Outbox, ToolCall, ToolResult};
use serde_json::{Map, Value, json};

/// The `_meta` key a tool call may name its conversation by, `{ id, title }`: read when Papote
/// sends it, which it does not yet (the call carries only `papote/workingFolder`).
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
            "start" | "restart" => self.start_tool(&args, call.name == "restart", out),
            "stop" => self.stop_tool(&args),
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
        let mut fields = Map::new();
        for key in ["name", "command", "cwd", "env"] {
            if let Some(v) = arguments.get(key).filter(|v| !v.is_null()) {
                fields.insert(key.into(), v.clone());
            }
        }
        let script = Script::from_value(&Value::Object(fields))?;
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
        // The note first: a file written with no note would read as a pull's change, never as
        // an approval, but the tab could not say who wrote it.
        self.approvals.saved_by_agent(&script, id, title, now_ms())?;
        let version = self.file.save(&scripts)?;
        out.event(SCRIPTS_CHANGED, json!({ "version": version }));
        let line = script.line().unwrap_or_else(|| script.argv.join(" "));
        let body = format!("An agent saved {}: {line}. It runs only once you choose Allow in the Runner tab.", script.name);
        out.notice(&format!("{} needs your OK", script.name), Some(&body));
        let (runs, _) = self.all_runs();
        let running = runs.iter().any(|r| is_live(r) && r["script"].as_str().is_some_and(|s| key_of(s) == script.key()));
        let mut said = format!(
            "{} {}: `{line}` in {}. It needs the person's OK before it can run: tell them to open {} in the Runner tab and choose Allow. No tool can allow it.",
            if replaced { "Replaced" } else { "Saved" },
            script.name,
            script.cwd.as_deref().unwrap_or("the workspace folder"),
            script.name
        );
        if running {
            said.push_str(" Its live run keeps the line it started with until it is restarted.");
        }
        Ok(ToolResult::text(said))
    }

    /// `start` or `restart`, then the wait when asked.
    fn start_tool(&mut self, args: &Args<'_>, restart: bool, out: &mut Outbox) -> Result<ToolResult, String> {
        let name = args.string("name")?;
        let timeout = args.opt_int("timeoutS", 1..=WAIT_MAX_S)?;
        let until = args.opt_string("until")?.map(Pattern::parse).transpose()?;
        let wait = args.opt_bool("wait")?.unwrap_or(false) || timeout.is_some() || until.is_some();
        let script = self.valid(&self.readable().map_err(|e| e.message)?, name).map_err(|e| e.message)?;
        if let State::NeedsOk { .. } = self.approvals.state(&script) {
            return Err(format!(
                "{} needs the person's OK before it can run: it was written outside the Runner tab's form (by an agent, a git pull or a hand edit) and the person has not allowed this line. No tool can allow it: ask the person to open {} in the Runner tab and choose Allow, then start it again.",
                script.name, script.name
            ));
        }
        let run = self.start(name, restart).map_err(|e| e.message)?;
        self.pump.track(self.core.as_mut(), &run, out);
        let mut answer = json!({ "run": brief(&run) });
        if wait {
            let id = run["id"].as_str().unwrap_or_default().to_owned();
            let seconds = timeout.unwrap_or(WAIT_DEFAULT_S);
            self.wait(&id, seconds, until.as_ref(), &mut answer)?;
        }
        Ok(ToolResult::json(&answer))
    }

    /// Reads the run from the core until it ends, a line matches `until`, or `seconds` pass;
    /// fills `answer` with the run as it is then, how the wait ended and the last lines.
    fn wait(&mut self, id: &str, seconds: u64, until: Option<&Pattern>, answer: &mut Value) -> Result<(), String> {
        let deadline = self.clock.now() + std::time::Duration::from_secs(seconds);
        let (mut cursor, mut dropped, mut tail) = (0u64, 0u64, Tail::new(WAIT_LINES));
        let reason = loop {
            let read = ask(self.core.as_mut(), "run.read", &json!({ "v": RUN_API, "run": id, "cursor": cursor }))?;
            cursor = read["cursor"].as_u64().unwrap_or(cursor);
            dropped += read["dropped"].as_u64().unwrap_or(0);
            let chunks = read["chunks"].as_array().map(Vec::as_slice).unwrap_or_default();
            let mut done = Vec::new();
            for c in chunks {
                done.extend(tail.push(c["text"].as_str().unwrap_or_default()));
            }
            answer["run"] = brief(&read["run"]);
            // Whole lines only: an open line is looked at once it ends.
            if let Some(line) = until.and_then(|p| done.iter().find(|l| p.matches(l))) {
                answer["matched"] = json!(line);
                break "matched";
            }
            // The record is taken before the log: an ended run's log is whole once a read of it
            // comes back empty.
            if crate::pump::is_final(&read["run"]) && chunks.is_empty() {
                break "ended";
            }
            if self.clock.now() >= deadline {
                break "timeout";
            }
            if chunks.is_empty() {
                self.clock.sleep(POLL);
            }
        };
        let (shown, _) = last_within(&tail.last(), tools::MAX_CHARS_DEFAULT as usize);
        answer["waited"] = json!({ "until": reason, "lines": shown.len() });
        if dropped > 0 {
            answer["dropped"] = json!(dropped);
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

/// A run as an agent reads it: `{ id, script, state, pid?, startedAt, endedAt?, exitCode?,
/// owner }`, `owner` `person` or `{ agent: title }`.
pub fn brief(run: &Value) -> Value {
    let mut b = Map::new();
    for key in ["id", "script", "state", "pid", "startedAt", "endedAt", "exitCode"] {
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

/// A script of the tab's list as an agent reads it.
fn for_agent(s: &Value) -> Value {
    let mut v = json!({ "name": s["name"], "approval": s["approval"], "run": s["run"].as_object().map(|_| brief(&s["run"])) });
    if s["approval"] == "invalid" {
        v["problem"] = s["problem"].clone();
        return v;
    }
    v["command"] = s["line"].clone();
    v["cwd"] = s["cwd"].clone();
    v["env"] = s["env"].clone();
    if s["approval"] == "needs-ok" {
        v["needs"] = json!("the person's Allow in the Runner tab");
        if !s["savedBy"].is_null() {
            v["savedByAgent"] = s["savedBy"]["title"].as_str().map_or(json!(true), |t| json!(t));
        }
    }
    v
}
