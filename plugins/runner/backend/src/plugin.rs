//! The handlers the Runner tab calls (wiki: Runner plugin, build steps 4 to 7). The tab is marked
//! `actsForPerson`, so the core acts for the person while serving its calls.
//!
//! | Handler | Params | Answer |
//! |---|---|---|
//! | `scripts` | none | `{ file, scripts, runs, runsProblem? }` ([`Runner::scripts`]); `runs` the core's and the history's |
//! | `runs` | none | `{ runs }`: the runs as the pump last read them, and the history's; never asks the core, so a lent view (the Dashboard panel) may call it |
//! | `save` | `name`, `command`, `cwd?`, `env?`, `worktree?`, `previous?`, `version?` | `{ version, script, running }` |
//! | `delete` | `name`, `version?` | `{ version, stopped, forgotten }`; the script's history and stored logs go too |
//! | `allow` | `name`, `digest` | `{ script }` |
//! | `start`, `restart` | `name` | the core's run record |
//! | `stop` | `run` | the core's final run record |
//! | `log` | `run`, `from?` | a page of the stored log: `{ run, state, from, next, size, skipped, records }` ([`crate::stored`]) |
//! | `history` | `name` | `{ runs, runsProblem? }`: the script's runs, newest first ([`crate::history`]) |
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
//! version the form read), `exists`, `unknown`, `invalid`, `unreadable` or `worktree` (an agent's
//! start in its own folder that cannot be placed: `plugin_worktree.rs`).
//!
//! The core is asked through [`Labelling`], so every run record here is labelled: a worktree run
//! ([`crate::worktree`]) reads as a run of its script, with its `worktree`. The tab's own starts
//! run in the workspace folder; only an agent's call names another folder.

use crate::approval::{Approvals, By, Records, State, digest};
use crate::core::{Clock, Core, RUN_API, RealClock, ask, now_ms};
use crate::file::{Entry, Loaded, SHOWN, Scripts, Store, entry_name};
use crate::history::Keep;
use crate::pump::Pump;
use crate::script::{Script, key_of};
use crate::worktree::{Labelling, Worktrees};
use papote_plugin_sdk::{Args, Outbox, RpcError};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

/// The event every view of the plugin gets when the scripts changed, `{ version }`.
pub const SCRIPTS_CHANGED: &str = "scripts.changed";

/// A run still holding its process tree.
fn is_live(run: &Value) -> bool {
    matches!(run["state"].as_str(), Some("running" | "stopping"))
}

/// Whether `run` is of the script whose name key is `key`: its run in the workspace folder or
/// in an agent's ([`crate::worktree`]: a labelled record names its script).
fn is_of(run: &Value, key: &str) -> bool {
    run["script"].as_str().is_some_and(|s| key_of(s) == key)
}

/// Whether `run` ran in an agent's own folder.
fn in_worktree(run: &Value) -> bool {
    run["worktree"].is_string()
}

/// A refusal the tab acts on, with `data.reason`.
fn refused(reason: &str, message: impl Into<String>) -> RpcError {
    RpcError::failed(message).with_data(json!({ "reason": reason }))
}

pub struct Runner {
    core: Box<dyn Core>,
    file: Store,
    approvals: Approvals,
    pump: Pump,
    /// What a tool that waits reads the time from and sleeps on.
    clock: Box<dyn Clock>,
    /// The worktree runs' names, shared with the [`Labelling`] core.
    worktrees: Rc<RefCell<Worktrees>>,
}

impl Runner {
    /// The plugin over `core`, `runner.json` in `scripts_dir`, its approvals in `data`.
    pub fn new(core: Box<dyn Core>, scripts_dir: impl Into<PathBuf>, data: impl Into<PathBuf>) -> Runner {
        let data = data.into();
        let clock = Box::new(RealClock::default());
        let worktrees = Rc::new(RefCell::new(Worktrees::new(&data)));
        let core = Box::new(Labelling { inner: core, worktrees: worktrees.clone() });
        Runner { core, file: Store::new(scripts_dir), approvals: Approvals::new(&data), pump: Pump::new(data), clock, worktrees }
    }

    /// The same plugin, its approvals counting only for the scripts folder `folder`
    /// ([`crate::approval::folder_identity`]).
    pub fn in_folder(mut self, folder: Option<String>) -> Runner {
        self.approvals = self.approvals.in_folder(folder);
        self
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
            "runs" => {
                only(&[])?;
                Ok(self.known_runs())
            }
            "save" => {
                only(&["name", "command", "cwd", "env", "worktree", "previous", "version"])?;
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
                let run = self.start(name, method == "restart", None)?;
                self.pump.track(self.core.as_mut(), &run, out);
                Ok(run)
            }
            "stop" => {
                only(&["run"])?;
                let run = run_arg(&args)?;
                let ended = ask(self.core.as_mut(), "run.stop", &json!({ "v": RUN_API, "run": run })).map_err(RpcError::failed)?;
                self.pump.note(&ended);
                Ok(ended)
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
        let (runs, problem) = match self.runs() {
            Ok(runs) => (runs, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        (self.with_history(runs), problem)
    }

    /// `runs`, then the history's runs that are not among them.
    fn with_history(&self, mut runs: Vec<Value>) -> Vec<Value> {
        let held: Vec<String> = runs.iter().filter_map(|r| r["id"].as_str().map(str::to_owned)).collect();
        runs.extend(self.pump.history.read().iter().filter(|h| !held.iter().any(|id| h["id"] == id.as_str())).map(crate::history::as_run));
        runs
    }

    /// The `runs` handler, for a view that may not ask the core (the Dashboard's lent panel: the
    /// host answers `run.list` only for an agent's call or a view acting for the person): the
    /// core's runs as the pump last listed or read them ([`Pump::live_runs`]), then the
    /// history's, `{ runs }`. Nothing is asked of the core.
    fn known_runs(&self) -> Value {
        let live: Vec<Value> = self.pump.live_runs().cloned().collect();
        json!({ "runs": self.with_history(live) })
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
        let records = self.approvals.records();
        let scripts: Vec<Value> = entries.iter().map(|e| listed(e, &records, &runs)).collect();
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
        let script = script_from(params).map_err(|why| refused("invalid", why))?;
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
        out.event(SCRIPTS_CHANGED, json!({ "version": version }));
        // The file is written: a failure from here on says so, since the form must not offer
        // to write it again as if nothing had happened.
        let half = |why: String| {
            RpcError::failed(format!("{} was saved in {SHOWN}, but your approval of it could not be recorded, so it needs your OK: {why}", script.name))
        };
        if let Some(old) = old_name.filter(|o| key_of(o) != script.key()) {
            self.approvals.forget(&old).map_err(half)?;
        }
        self.approvals.record(&script, By::Written, now_ms()).map_err(half)?;
        let (runs, _) = self.all_runs();
        let running = runs.iter().any(|r| is_live(r) && (is_of(r, &script.key()) || previous.is_some_and(|p| is_of(r, &key_of(p)))));
        let listed = listed(&Entry { raw: script.to_value(), script: Ok(script) }, &self.approvals.records(), &runs);
        Ok(json!({ "version": version, "script": listed, "running": running }))
    }

    /// Stops the script's live run, removes it from the file with its approval, and forgets its
    /// ended runs in the core.
    fn delete(&mut self, args: &Args<'_>, out: &mut Outbox) -> Result<Value, RpcError> {
        let name = args.string("name").map_err(RpcError::invalid_params)?;
        let (scripts, version) = self.writable()?;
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
        let (version, forgotten) = self.remove_script(scripts, i, name, &mine, out).map_err(RpcError::failed)?;
        Ok(json!({ "version": version, "stopped": stopped, "forgotten": forgotten }))
    }

    /// Removes the script at `i` of `scripts`, named `name`, from the file, with its approval,
    /// its runs `mine` in the core (none of them live any more), and its stored logs and
    /// history; answers the file's new version and how many runs the core forgot. The tab's
    /// `delete` and the `delete_script` tool both end here.
    fn remove_script(&mut self, mut scripts: Scripts, i: usize, name: &str, mine: &[&Value], out: &mut Outbox) -> Result<(String, usize), String> {
        scripts.entries.remove(i);
        let version = self.file.save(&scripts)?;
        out.event(SCRIPTS_CHANGED, json!({ "version": version }));
        self.approvals.forget(name).map_err(|why| format!("{name} was removed from {SHOWN}, but its approval record was not: {why}"))?;
        let mut forgotten = 0;
        for run in mine {
            let id = run["id"].as_str().unwrap_or_default();
            match ask(self.core.as_mut(), "run.forget", &json!({ "v": RUN_API, "run": id })) {
                Ok(_) => {
                    self.pump.untrack(id);
                    forgotten += 1;
                }
                Err(why) => eprintln!("runner: the run {id} of {name} was not forgotten: {why}"),
            }
        }
        self.pump.remove_script(&key_of(name), out);
        Ok((version, forgotten))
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
        Ok(json!({ "script": listed(&Entry { raw: script.to_value(), script: Ok(script) }, &self.approvals.records(), &runs) }))
    }

    /// Starts (or restarts) the script named `name` if, read from the file now, its digest is
    /// the one the person approved. `meta` is an agent's tool call's `_meta` (`None` for the tab):
    /// a `worktree` script then runs in its working folder, under a name of its own
    /// ([`Runner::placed`]).
    fn start(&mut self, name: &str, restart: bool, meta: Option<&Value>) -> Result<Value, RpcError> {
        let scripts = self.readable()?;
        let script = self.valid(&scripts, name)?;
        if let State::NeedsOk { .. } = self.approvals.state(&script) {
            return Err(refused("needs-ok", format!("{} needs your OK before it can run: open it in the Runner tab and choose Allow", script.name)));
        }
        let (run_name, cwd) = match self.placed(&script, &scripts, meta)? {
            Some(p) => (p.name, Some(p.cwd)),
            None => (script.name.clone(), script.cwd.clone()),
        };
        let mut params = json!({ "v": RUN_API, "script": run_name, "program": script.argv[0], "args": script.argv[1..], "env": script.env });
        if let Some(cwd) = &cwd {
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

/// The script a call's `name`, `command`, `cwd`, `env` and `worktree` describe, a null one left
/// out: the tab's `save` and the `save_script` tool both read it so.
fn script_from(params: &Value) -> Result<Script, String> {
    let mut fields = Map::new();
    for key in ["name", "command", "cwd", "env", "worktree"] {
        if let Some(v) = params.get(key).filter(|v| !v.is_null()) {
            fields.insert(key.into(), v.clone());
        }
    }
    Script::from_value(&Value::Object(fields))
}

/// Refuses when the call names a file version other than the one on disk.
fn check_version(args: &Args<'_>, version: &str) -> Result<(), RpcError> {
    match args.opt_string("version").map_err(RpcError::invalid_params)? {
        Some(v) if v != version => Err(refused("changed", format!("{SHOWN} changed since it was read: look at it again"))),
        _ => Ok(()),
    }
}

/// One entry for the tab: a valid script `{ name, command, line, program, args, cwd, env,
/// worktree, digest, approval: allowed | needs-ok, allowed?, savedBy?, run, worktreeRuns }`,
/// `allowed` the script as last approved when it changed since (with its `program` and `args` as
/// the core would get them, for **Allow** to show each word), `savedBy` `{ by: "agent",
/// conversation, title, at }` when an agent's `save_script` wrote this very line; an invalid one
/// `{ name, raw, approval: invalid, problem, run, worktreeRuns }`. `run` is its live run in the
/// workspace folder, else its latest there, else null; `worktreeRuns` its live runs in agents'
/// own folders, oldest first. `records` is [`Approvals::records`], read once for the whole list.
pub fn listed(entry: &Entry, records: &Records, runs: &[Value]) -> Value {
    let name = entry_name(&entry.raw);
    let key = name.map(key_of);
    let mine: Vec<&Value> = runs.iter().filter(|r| key.as_ref().is_some_and(|k| is_of(r, k))).collect();
    let run = mine.iter().filter(|r| !in_worktree(r)).max_by_key(|r| (is_live(r), r["startedAt"].as_u64().unwrap_or(0))).map(|r| (*r).clone());
    let mut elsewhere: Vec<Value> = mine.iter().filter(|r| in_worktree(r) && is_live(r)).map(|r| (*r).clone()).collect();
    elsewhere.sort_by_key(|r| r["startedAt"].as_u64().unwrap_or(0));
    let Ok(s) = &entry.script else {
        return json!({ "name": name, "raw": entry.raw, "approval": "invalid", "problem": entry.script.as_ref().err(), "run": run, "worktreeRuns": elsewhere });
    };
    let d = digest(s);
    let mut v = json!({
        "name": s.name, "command": entry.raw["command"], "line": s.line(), "program": s.argv[0], "args": s.argv[1..],
        "cwd": s.cwd, "env": s.env, "worktree": s.worktree, "digest": d, "run": run, "worktreeRuns": elsewhere,
    });
    match records.state(s, &d) {
        State::Allowed => v["approval"] = json!("allowed"),
        State::NeedsOk { allowed } => {
            v["approval"] = json!("needs-ok");
            v["allowed"] = allowed.map_or(Value::Null, with_words);
            v["savedBy"] = records.saved_by(s, &d).unwrap_or(Value::Null);
        }
    }
    v
}

/// A script as recorded `{ name, command, cwd?, env? }`, with its `program` and `args` when it
/// still reads as a script (a record made before a check was added may not).
fn with_words(mut approved: Value) -> Value {
    if let Ok(s) = Script::from_value(&approved) {
        approved["program"] = json!(s.argv[0]);
        approved["args"] = json!(s.argv[1..]);
    }
    approved
}

#[path = "plugin_logs.rs"]
mod logs;

#[path = "plugin_tools.rs"]
mod agent;

#[path = "plugin_read.rs"]
mod read;

#[path = "plugin_worktree.rs"]
mod worktree_runs;

#[cfg(test)]
#[path = "plugin_tools_tests.rs"]
mod tools_tests;

#[cfg(test)]
#[path = "plugin_tests.rs"]
mod tests;
