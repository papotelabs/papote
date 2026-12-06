//! The handlers the Runner tab calls (wiki: Runner plugin, build steps 4 to 7). The tab is marked
//! `actsForPerson`, so the core acts for the person while serving its calls.
//!
//! | Handler | Params | Answer |
//! |---|---|---|
//! | `scripts` | none | `{ file, scripts, runs, runsProblem? }` ([`Runner::scripts`]); `runs` the core's and the history's |
//! | `save` | `name`, `command`, `cwd?`, `env?`, `previous?`, `version?` | `{ version, script, running }` |
//! | `delete` | `name`, `version?` | `{ version, stopped, forgotten }`; the script's history and stored logs go too |
//! | `allow` | `name`, `digest` | `{ script }` |
//! | `start`, `restart` | `name` | the core's run record |
//! | `stop` | `run` | the core's final run record |
//! | `log` | `run`, `from?` | a page of the stored log: `{ run, state, from, next, size, skipped, records }` ([`crate::stored`]) |
//! | `history` | `name` | `{ runs }`: the script's runs, newest first ([`crate::history`]) |
//! | `deleteLog` | `run` | `{ run }`: an ended run's stored log removed |
//! | `tail` | `run` | `{ run, lines: [{ text, stream }] }`: the last error lines ([`crate::tail`]) |
//!
//! **Only a person writes or allows.** `save` and `allow` record the script's digest as the
//! person's ([`Approvals`]); handlers are reached only from the plugin's own views, never by an
//! agent, whose tools (`plugin_tools.rs`, `plugin_read.rs`, step 8) reach neither: an agent's
//! `save_script` writes the file and notes the save, which allows nothing. `start` and `restart` read the file
//! again and send the core only a script whose digest is the recorded one: that check is the
//! gate, since the core cannot tell an allowed command from another.
//!
//! A refusal the tab acts on carries `data.reason`: `needs-ok`, `changed` (the file is not the
//! version the form read), `exists`, `unknown`, `invalid` or `unreadable`.

use crate::approval::{Approvals, By, State, digest};
use crate::core::{Clock, Core, RUN_API, RealClock, ask};
use crate::file::{Entry, Loaded, SHOWN, Scripts, Store, entry_name};
use crate::history::Keep;
use crate::pump::Pump;
use crate::script::{Script, key_of};
use papote_plugin_sdk::{Args, Outbox, RpcError};
use serde_json::{Map, Value, json};
use std::path::PathBuf;

/// The event every view of the plugin gets when the scripts changed, `{ version }`.
pub const SCRIPTS_CHANGED: &str = "scripts.changed";

/// A run still holding its process tree.
fn is_live(run: &Value) -> bool {
    matches!(run["state"].as_str(), Some("running" | "stopping"))
}

/// Whether `run` is of the script whose name key is `key`.
fn is_of(run: &Value, key: &str) -> bool {
    run["script"].as_str().is_some_and(|s| key_of(s) == key)
}

/// A refusal the tab acts on, with `data.reason`.
fn refused(reason: &str, message: impl Into<String>) -> RpcError {
    RpcError::failed(message).with_data(json!({ "reason": reason }))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

pub struct Runner {
    core: Box<dyn Core>,
    file: Store,
    approvals: Approvals,
    pump: Pump,
    /// What a tool that waits reads the time from and sleeps on.
    clock: Box<dyn Clock>,
}

impl Runner {
    /// The plugin over `core`, `runner.json` in `scripts_dir`, its approvals in `data`.
    pub fn new(core: Box<dyn Core>, scripts_dir: impl Into<PathBuf>, data: impl Into<PathBuf>) -> Runner {
        let data = data.into();
        let clock = Box::new(RealClock::default());
        Runner { core, file: Store::new(scripts_dir), approvals: Approvals::new(&data), pump: Pump::new(data), clock }
    }

    /// The same plugin on another clock (a test's).
    pub fn with_clock(mut self, clock: Box<dyn Clock>) -> Runner {
        self.clock = clock;
        self
    }

    /// A tick of the pump's timer ([`Pump::tick`]).
    pub fn tick(&mut self, out: &mut Outbox) {
        self.pump.tick(self.core.as_mut(), out);
    }

    /// The settings, from `initialize` or changed: the rotation's bounds. The timer is set, so
    /// the first tick lists the core's runs and stores what they printed meanwhile.
    pub fn settings(&mut self, values: &Value, out: &mut Outbox) {
        self.pump.set_keep(Keep::from_settings(values), out);
        self.pump.arm(out);
    }

    /// Answers handler `method`. Each call sets the pump's timer: a tick with nothing to store
    /// stops it.
    pub fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        self.pump.arm(out);
        let args = Args::new(params);
        let only = |known: &[&str]| args.only_for(known, method).map_err(RpcError::invalid_params);
        match method {
            "scripts" => {
                only(&[])?;
                self.scripts()
            }
            "save" => {
                only(&["name", "command", "cwd", "env", "previous", "version"])?;
                self.save(params, out)
            }
            "delete" => {
                only(&["name", "version"])?;
                self.delete(&args, out)
            }
            "allow" => {
                only(&["name", "digest"])?;
                self.allow(&args, out)
            }
            "start" | "restart" => {
                only(&["name"])?;
                let name = args.string("name").map_err(RpcError::invalid_params)?;
                let run = self.start(name, method == "restart")?;
                self.pump.track(self.core.as_mut(), &run, out);
                Ok(run)
            }
            "stop" => {
                only(&["run"])?;
                let run = args.string("run").map_err(RpcError::invalid_params)?;
                ask(self.core.as_mut(), "run.stop", &json!({ "v": RUN_API, "run": run })).map_err(RpcError::failed)
            }
            "log" => {
                only(&["run", "from"])?;
                let from = args.opt_int_at_least("from", 0).map_err(RpcError::invalid_params)?;
                self.log(run_arg(&args)?, from)
            }
            "history" => {
                only(&["name"])?;
                let name = args.string("name").map_err(RpcError::invalid_params)?;
                self.history(name)
            }
            "deleteLog" => {
                only(&["run"])?;
                self.pump.delete_log(run_arg(&args)?, out).map_err(RpcError::failed)
            }
            "tail" => {
                only(&["run"])?;
                self.tail(run_arg(&args)?, out)
            }
            _ => Err(RpcError::no_method(method)),
        }
    }

    /// The file read now; an I/O failure is the handler's.
    fn load(&self) -> Result<Loaded, RpcError> {
        self.file.load().map_err(RpcError::failed)
    }

    /// The file's scripts, or a refusal when it cannot be written over.
    fn writable(&self) -> Result<(Scripts, String), RpcError> {
        match self.load()? {
            Loaded::Missing => Ok((Scripts::default(), String::new())),
            Loaded::Read { scripts, version } => Ok((scripts, version)),
            Loaded::Unreadable { reason, .. } => Err(refused("unreadable", format!("{SHOWN} cannot be read, so it is not written over: {reason}"))),
        }
    }

    /// The file's scripts to run or allow: none when it is missing, a refusal when it cannot
    /// be read.
    fn readable(&self) -> Result<Scripts, RpcError> {
        match self.load()? {
            Loaded::Missing => Ok(Scripts::default()),
            Loaded::Read { scripts, .. } => Ok(scripts),
            Loaded::Unreadable { reason, .. } => Err(refused("unreadable", format!("{SHOWN} cannot be read: {reason}"))),
        }
    }

    /// The core's runs of the workspace, or why not.
    fn runs(&mut self) -> Result<Vec<Value>, String> {
        let answer = ask(self.core.as_mut(), "run.list", &json!({ "v": RUN_API }))?;
        Ok(answer["runs"].as_array().cloned().unwrap_or_default())
    }

    /// The core's runs, then the history's it no longer holds ([`crate::history::as_run`]): a
    /// script's last run outlives the core forgetting it.
    fn all_runs(&mut self) -> (Vec<Value>, Option<String>) {
        let (mut runs, problem) = match self.runs() {
            Ok(runs) => (runs, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        let held: Vec<String> = runs.iter().filter_map(|r| r["id"].as_str().map(str::to_owned)).collect();
        runs.extend(self.pump.history.read().iter().filter(|h| !held.iter().any(|id| h["id"] == id.as_str())).map(crate::history::as_run));
        (runs, problem)
    }

    /// The whole list for the tab: `file { state: missing | read | unreadable, version,
    /// problem? }`, each script ([`listed`]), and the runs, the core's and the history's.
    fn scripts(&mut self) -> Result<Value, RpcError> {
        let loaded = self.load()?;
        let (runs, runs_problem) = self.all_runs();
        let (state, problem, entries) = match &loaded {
            Loaded::Missing => ("missing", None, &[][..]),
            Loaded::Read { scripts, .. } => ("read", None, &scripts.entries[..]),
            Loaded::Unreadable { reason, .. } => ("unreadable", Some(reason.clone()), &[][..]),
        };
        let scripts: Vec<Value> = entries.iter().map(|e| listed(e, &self.approvals, &runs)).collect();
        let mut answer = json!({
            "file": { "state": state, "version": loaded.version(), "path": SHOWN, "problem": problem },
            "scripts": scripts,
            "runs": runs,
        });
        if let Some(why) = runs_problem {
            answer["runsProblem"] = json!(why);
        }
        Ok(answer)
    }

    /// Writes the person's script (new, or in place of `previous`) and records its digest: what
    /// the person writes in the tab can start at once.
    fn save(&mut self, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        let mut fields = Map::new();
        for key in ["name", "command", "cwd", "env"] {
            if let Some(v) = params.get(key).filter(|v| !v.is_null()) {
                fields.insert(key.into(), v.clone());
            }
        }
        let script = Script::from_value(&Value::Object(fields)).map_err(|why| refused("invalid", why))?;
        let args = Args::new(params);
        let previous = args.opt_string("previous").map_err(RpcError::invalid_params)?;
        let (mut scripts, version) = self.writable()?;
        check_version(&args, &version)?;
        let at = match previous {
            Some(p) => Some(scripts.index_of(p).ok_or_else(|| refused("unknown", format!("there is no script {p} in {SHOWN} any more")))?),
            None => None,
        };
        if let Some(clash) = scripts.index_of(&script.name).filter(|&i| Some(i) != at) {
            let taken = entry_name(&scripts.entries[clash].raw).unwrap_or_default();
            return Err(refused("exists", format!("there is already a script named {taken}: names are unique, ignoring case")));
        }
        let entry = Entry { raw: script.to_value(), script: Ok(script.clone()) };
        let old_name = at.and_then(|i| entry_name(&scripts.entries[i].raw).map(str::to_owned));
        match at {
            Some(i) => scripts.entries[i] = entry,
            None => scripts.entries.push(entry),
        }
        let version = self.file.save(&scripts).map_err(RpcError::failed)?;
        if let Some(old) = old_name.filter(|o| key_of(o) != script.key()) {
            self.approvals.forget(&old).map_err(RpcError::failed)?;
        }
        self.approvals.record(&script, By::Written, now_ms()).map_err(RpcError::failed)?;
        out.event(SCRIPTS_CHANGED, json!({ "version": version }));
        let (runs, _) = self.all_runs();
        let running = runs.iter().any(|r| is_live(r) && (is_of(r, &script.key()) || previous.is_some_and(|p| is_of(r, &key_of(p)))));
        let listed = listed(&Entry { raw: script.to_value(), script: Ok(script) }, &self.approvals, &runs);
        Ok(json!({ "version": version, "script": listed, "running": running }))
    }

    /// Stops the script's live run, removes it from the file with its approval, and forgets its
    /// ended runs in the core.
    fn delete(&mut self, args: &Args<'_>, out: &mut Outbox) -> Result<Value, RpcError> {
        let name = args.string("name").map_err(RpcError::invalid_params)?;
        let (mut scripts, version) = self.writable()?;
        check_version(args, &version)?;
        let i = scripts.index_of(name).ok_or_else(|| refused("unknown", format!("there is no script {name} in {SHOWN}")))?;
        let key = key_of(name);
        let runs = self.runs().map_err(RpcError::failed)?;
        let mine: Vec<&Value> = runs.iter().filter(|r| is_of(r, &key)).collect();
        let mut stopped = Value::Null;
        for run in mine.iter().filter(|r| is_live(r)) {
            let id = run["id"].as_str().unwrap_or_default();
            ask(self.core.as_mut(), "run.stop", &json!({ "v": RUN_API, "run": id }))
                .map_err(|why| RpcError::failed(format!("{name} was not deleted: its run could not be stopped: {why}")))?;
            stopped = json!(id);
        }
        scripts.entries.remove(i);
        let version = self.file.save(&scripts).map_err(RpcError::failed)?;
        self.approvals.forget(name).map_err(RpcError::failed)?;
        let mut forgotten = 0;
        for run in &mine {
            let id = run["id"].as_str().unwrap_or_default();
            match ask(self.core.as_mut(), "run.forget", &json!({ "v": RUN_API, "run": id })) {
                Ok(_) => {
                    self.pump.untrack(id);
                    forgotten += 1;
                }
                Err(why) => eprintln!("runner: the run {id} of {name} was not forgotten: {why}"),
            }
        }
        self.pump.remove_script(&key, out);
        out.event(SCRIPTS_CHANGED, json!({ "version": version }));
        Ok(json!({ "version": version, "stopped": stopped, "forgotten": forgotten }))
    }

    /// Records the person's **Allow** of the script as the tab showed it: `digest` is the one the
    /// list gave, so a file changed between showing and clicking is refused, never allowed unseen.
    fn allow(&mut self, args: &Args<'_>, out: &mut Outbox) -> Result<Value, RpcError> {
        let name = args.string("name").map_err(RpcError::invalid_params)?;
        let shown = args.string("digest").map_err(RpcError::invalid_params)?;
        let script = self.valid(&self.readable()?, name)?;
        if digest(&script) != shown {
            return Err(refused("changed", format!("{name} changed in {SHOWN} since it was shown: look at it again before allowing it")));
        }
        self.approvals.record(&script, By::Allowed, now_ms()).map_err(RpcError::failed)?;
        out.event(SCRIPTS_CHANGED, json!({}));
        let (runs, _) = self.all_runs();
        Ok(json!({ "script": listed(&Entry { raw: script.to_value(), script: Ok(script) }, &self.approvals, &runs) }))
    }

    /// Starts (or restarts) the script named `name` if, read from the file now, its digest is
    /// the one the person approved.
    fn start(&mut self, name: &str, restart: bool) -> Result<Value, RpcError> {
        let script = self.valid(&self.readable()?, name)?;
        if let State::NeedsOk { .. } = self.approvals.state(&script) {
            return Err(refused("needs-ok", format!("{} needs your OK before it can run: open it in the Runner tab and choose Allow", script.name)));
        }
        let mut params = json!({ "v": RUN_API, "script": script.name, "program": script.argv[0], "args": script.argv[1..], "env": script.env });
        if let Some(cwd) = &script.cwd {
            params["cwd"] = json!(cwd);
        }
        if restart {
            params["restart"] = json!(true);
        }
        ask(self.core.as_mut(), "run.start", &params).map_err(RpcError::failed)
    }

    /// The valid script named `name`, or why not.
    fn valid(&self, scripts: &Scripts, name: &str) -> Result<Script, RpcError> {
        let i = scripts.index_of(name).ok_or_else(|| refused("unknown", format!("there is no script {name} in {SHOWN}")))?;
        scripts.entries[i].script.clone().map_err(|why| refused("invalid", format!("{name} cannot run: {why}")))
    }
}

/// The `run` param: a run id of the core, which also names its stored log.
fn run_arg<'a>(args: &Args<'a>) -> Result<&'a str, RpcError> {
    let run = args.string("run").map_err(RpcError::invalid_params)?;
    if crate::stored::is_run_id(run) { Ok(run) } else { Err(RpcError::invalid_params(format!("{run} is not a run id"))) }
}

/// Refuses when the call names a file version other than the one on disk.
fn check_version(args: &Args<'_>, version: &str) -> Result<(), RpcError> {
    match args.opt_string("version").map_err(RpcError::invalid_params)? {
        Some(v) if v != version => Err(refused("changed", format!("{SHOWN} changed since it was read: look at it again"))),
        _ => Ok(()),
    }
}

/// One entry for the tab: a valid script `{ name, command, line, program, args, cwd, env,
/// digest, approval: allowed | needs-ok, allowed?, savedBy?, run }`, `allowed` the script as last
/// approved when it changed since, `savedBy` `{ by: "agent", conversation, title, at }` when an
/// agent's `save_script` wrote this very line; an invalid one `{ name, raw, approval: invalid, problem, run }`. `run`
/// is its live run, else its latest, else null.
pub fn listed(entry: &Entry, approvals: &Approvals, runs: &[Value]) -> Value {
    let name = entry_name(&entry.raw);
    let run = name.map(key_of).and_then(|key| {
        let mine = runs.iter().filter(|r| is_of(r, &key));
        mine.max_by_key(|r| (is_live(r), r["startedAt"].as_u64().unwrap_or(0))).cloned()
    });
    let Ok(s) = &entry.script else {
        return json!({ "name": name, "raw": entry.raw, "approval": "invalid", "problem": entry.script.as_ref().err(), "run": run });
    };
    let mut v = json!({
        "name": s.name, "command": entry.raw["command"], "line": s.line(), "program": s.argv[0], "args": s.argv[1..],
        "cwd": s.cwd, "env": s.env, "digest": digest(s), "run": run,
    });
    match approvals.state(s) {
        State::Allowed => v["approval"] = json!("allowed"),
        State::NeedsOk { allowed } => {
            v["approval"] = json!("needs-ok");
            v["allowed"] = allowed.unwrap_or(Value::Null);
            v["savedBy"] = approvals.saved_by(s).unwrap_or(Value::Null);
        }
    }
    v
}

#[path = "plugin_logs.rs"]
mod logs;

#[path = "plugin_tools.rs"]
mod agent;

#[path = "plugin_read.rs"]
mod read;

#[cfg(test)]
#[path = "plugin_tools_tests.rs"]
mod tools_tests;

#[cfg(test)]
#[path = "plugin_tests.rs"]
mod tests;
