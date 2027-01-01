//! What the handlers and the tools do on the runs. A run is made `pending` by the tab (`createRun`)
//! with the agent's task, begun by the agent (`begin_run`) and ended by it (`end_run`); several may
//! be pending or running at once. A pending run the agent never began, for more than
//! [`PENDING_MINUTES`], is a failed one ([`Qa::runs_now`] says so and saves it); a running run
//! whose agent's turn ended without `end_run` is a stopped one ([`crate::run_watch`]). Like
//! [`crate::ops`], each reads the files again and ends a change with the event
//! [`CHANGED`](crate::plugin::CHANGED).

use crate::model::{Begin, check_run_id, conversation, pending_run, str_of};
use crate::paging::{PAGE, json_len};
use crate::plugin::Qa;
use crate::prompt::{LABEL, label, task};
use crate::run_watch::{AGENT_AT, caller_ref, resumable};
use crate::scenario::{MAX_NAME, Scenario};
use crate::worktree::{Here, WORKTREE};
use papote_plugin_sdk::{Args, Outbox};
use serde_json::{Value, json};

type Done = Result<Value, String>;

/// How long a run may stay `pending` before it counts as failed.
pub const PENDING_MINUTES: u64 = 60;
/// The longest a run's summary may be.
const MAX_SUMMARY: usize = 4000;

fn active(run: &Value) -> bool {
    matches!(str_of(run, "state"), "pending" | "running")
}

/// Whether `run` was ever begun: `begin_run` always writes its `branch`, so a run with none that
/// is not pending expired without being begun ([`Qa::fresh`]), however old the file.
fn began(run: &Value) -> bool {
    str_of(run, "state") == "running"
        || (str_of(run, "state") != "pending" && run["branch"].is_string())
}

/// The ids of the findings `run` met again, open and first found by another run.
pub(crate) fn known_ids(run: &Value) -> impl Iterator<Item = &str> {
    run["knownFindingIds"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

/// Takes out of `old` each run that first found a finding a run kept met again, and so on for
/// the runs spared so.
fn spare_first_runs<'r>(runs: &'r [Value], findings: &[Value], old: &mut Vec<&'r str>) {
    let first_of = |id: &str| {
        findings
            .iter()
            .find(|f| str_of(f, "id") == id)
            .map(|f| str_of(f, "runId").to_owned())
    };
    loop {
        let doomed = |id: &str| old.contains(&id);
        let spared: Vec<String> = runs
            .iter()
            .filter(|r| !doomed(str_of(r, "id")))
            .flat_map(known_ids)
            .filter_map(first_of)
            .filter(|id| doomed(id))
            .collect();
        if spared.is_empty() {
            return;
        }
        old.retain(|id| !spared.iter().any(|s| s == id));
    }
}

pub(crate) fn no_scenario(id: &str) -> String {
    format!(
        "No scenario has the id {id} in {}/scenarios.",
        crate::store::SHOWN_DIR
    )
}

impl Qa {
    /// A run that is `pending` for too long, as the failed one it is (saved so); any other run as
    /// it is.
    fn fresh(&self, mut run: Value) -> Result<Value, String> {
        let limit = PENDING_MINUTES * 60_000;
        let started = run["startedAt"].as_u64().unwrap_or_default();
        if str_of(&run, "state") != "pending"
            || (self.sources.now)().saturating_sub(started) <= limit
        {
            return Ok(run);
        }
        run["state"] = json!("failed");
        run["endedAt"] = json!(started + limit);
        run["note"] = json!(format!(
            "The agent never began this run: no begin_run came within {PENDING_MINUTES} minutes."
        ));
        if let Err(e) = self.store.save_run(&run) {
            eprintln!("{e}");
        }
        Ok(run)
    }

    /// Every run, newest first, the pending ones that are too old made failed and the running ones
    /// whose agent's turn is over made stopped ([`crate::run_watch`]).
    pub(crate) fn runs_now(&self) -> Result<Vec<Value>, String> {
        let mut runs = self
            .store
            .runs()?
            .into_iter()
            .map(|run| self.fresh(run))
            .collect::<Result<Vec<_>, String>>()?;
        self.settle(&mut runs);
        Ok(runs)
    }

    /// Keeps the newest `keepRuns` runs that began: deletes the older folders and the findings
    /// of them. Called only once a run is begun ([`Qa::begin_run`]): what the tab prepares before
    /// the person's go-ahead never costs the history. A pending run neither takes a slot nor goes;
    /// one that expired without being begun ([`began`]) takes no slot of the begun ones: the
    /// newest `keepRuns` of those are kept apart. A running run is never deleted, nor one whose
    /// agent may still come back to it ([`resumable`]), nor the first run of a finding a kept run
    /// met again (`knownFindingIds`): the finding and its evidence live in that run. Nor is the
    /// newest begun run of a scenario (what `last_run` answers), nor a run that first found a
    /// finding still open: several batches at once begin more than `keepRuns` runs in minutes.
    ///
    /// findings.json is read only when some run may go, and nothing goes when it cannot be read.
    /// The folders go first, and only the findings of those that went after: a folder that cannot
    /// be deleted keeps its run and its findings, and the other old runs still go.
    pub(crate) fn prune(&self) -> Result<(), String> {
        let runs = self.runs_now()?;
        let now = (self.sources.now)();
        let ended = |r: &&Value| str_of(r, "state") != "pending";
        let begun = runs.iter().filter(|r| began(r));
        let expired = runs.iter().filter(ended).filter(|r| !began(r));
        let mut old: Vec<&str> = begun
            .skip(self.keep_runs)
            .chain(expired.skip(self.keep_runs))
            .filter(|r| !active(r) && !resumable(r, now))
            .map(|r| str_of(r, "id"))
            .collect();
        // The newest begun run of each scenario stays: last_run answers it.
        let mut seen: Vec<&str> = Vec::new();
        for run in runs.iter().filter(|r| began(r)) {
            let scenario = str_of(run, "scenario");
            if !seen.contains(&scenario) {
                seen.push(scenario);
                old.retain(|id| *id != str_of(run, "id"));
            }
        }
        if old.is_empty() {
            return Ok(());
        }
        let mut findings = self.store.findings()?;
        // A run that first found a finding still open (new, fixing) stays with it.
        old.retain(|id| {
            !findings.iter().any(|f| {
                str_of(f, "runId") == *id && matches!(str_of(f, "state"), "new" | "fixing")
            })
        });
        spare_first_runs(&runs, &findings, &mut old);
        let mut failed = Ok(());
        old.retain(|id| match self.store.remove_run(id) {
            Ok(()) => true,
            Err(e) => {
                if failed.is_ok() {
                    failed = Err(e);
                }
                false
            }
        });
        let before = findings.len();
        findings.retain(|f| !old.contains(&str_of(f, "runId")));
        if findings.len() != before {
            self.store.save_findings(&findings)?;
        }
        failed
    }

    /// Saves a new pending run of `scenario`; of a batch, `batch` is its id and the run's
    /// position in it (from 1, in the order given to `createBatch`).
    pub(crate) fn new_pending(
        &mut self,
        scenario: &Scenario,
        batch: Option<(&str, usize)>,
    ) -> Result<Value, String> {
        let started = (self.sources.now)();
        let id = format!("r{started}{}", (self.sources.run_suffix)());
        let mut run = pending_run(&id, started, &scenario.id, &scenario.name);
        if let Some((batch, position)) = batch {
            run["batch"] = json!(batch);
            run["position"] = json!(position);
        }
        self.store.save_run(&run)?;
        Ok(run)
    }

    /// `createRun { scenario }`: a pending run, its conversation's title and the agent's task.
    /// Nothing is pruned: the person has not said yes yet ([`Qa::prune`]).
    pub(crate) fn create_run(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(args);
        a.only(&["scenario"])?;
        let id = a.string("scenario")?;
        let scenario = self.store.scenario(id)?.ok_or_else(|| no_scenario(id))?;
        let run = self.new_pending(&scenario, None)?;
        let run_id = str_of(&run, "id");
        let task = task(&self.settings, run_id, &scenario).inspect_err(|_| {
            let _ = self.store.remove_run(run_id);
        })?;
        Self::changed(out);
        Ok(json!({
            "runId": run_id,
            "title": format!("QA: {}", label(&scenario.name, MAX_NAME)),
            "task": task,
        }))
    }

    /// `attachConversation { runId, conversation: { id, title } }`: the conversation started for
    /// the run. Answers the run.
    pub(crate) fn attach_conversation(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(args);
        a.only(&["runId", "conversation"])?;
        let conversation = conversation(&a)?;
        let mut run = self.store.run(a.string("runId")?)?;
        run["conversation"] = conversation;
        self.store.save_run(&run)?;
        Self::changed(out);
        Ok(run)
    }

    /// `dropRun { runId }`: deletes a pending run whose start was cancelled or failed.
    pub(crate) fn drop_run(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(args);
        a.only(&["runId"])?;
        let run = self.store.run(a.string("runId")?)?;
        if str_of(&run, "state") != "pending" {
            return Err(format!(
                "Run {} is {}, not pending: only a run that was never begun is dropped.",
                str_of(&run, "id"),
                str_of(&run, "state")
            ));
        }
        self.store.remove_run(str_of(&run, "id"))?;
        Self::changed(out);
        Ok(json!({}))
    }

    /// The tool `begin_run`: turns the pending run `runId` running, or, given a `scenario`
    /// instead, creates a run of it and begins it. `caller` is the conversation the host says
    /// calls (`_meta["papote/conversation"]`), kept as `begunIn`: its turn is the run's life.
    /// A pending run is the tab's: it plays the main checkout's copy, and the call's worktree is
    /// not looked at. Given a `scenario` from a worktree, the worktree's copy wins and the run
    /// notes it in [`WORKTREE`]. The run is kept in the main checkout either way.
    pub(crate) fn begin_run(
        &mut self,
        args: &Value,
        caller: &Value,
        here: &Here,
        out: &mut Outbox,
    ) -> Done {
        let begin = Begin::from_args(args)?;
        let (mut run, wt) = match (&begin.run_id, &begin.scenario) {
            (Some(id), _) => {
                check_run_id(id)?;
                let run = self.fresh(self.store.run(id)?)?;
                if str_of(&run, "state") != "pending" {
                    return Err(format!(
                        "Run {id} is {}, not pending: only a run the tab created, and nobody began, is begun.",
                        str_of(&run, "state")
                    ));
                }
                (run, None)
            }
            (None, Some(id)) => {
                let wt = here.worktree()?;
                let shelf = self.shelf(wt.as_ref());
                let (scenario, found_in) = shelf.located(id)?.ok_or_else(|| shelf.missing(id))?;
                let found_in = found_in.map(str::to_owned);
                let mut run = self.new_pending(&scenario, None)?;
                if let Some(rel) = found_in {
                    run[WORKTREE] = json!(rel);
                }
                (run, wt)
            }
            (None, None) => return Err("runId or scenario is required".into()),
        };
        begin.apply(&mut run);
        run[AGENT_AT] = json!((self.sources.now)());
        if let Some(caller) = caller_ref(caller) {
            if run.get("conversation").is_none() {
                run["conversation"] = caller.clone();
            }
            run["begunIn"] = caller;
        }
        self.store.save_run(&run)?;
        // The run is begun: a history that cannot be pruned now is pruned at the next begin.
        if let Err(e) = self.prune() {
            eprintln!("{e}");
        }
        Self::changed(out);
        let run_id = str_of(&run, "id");
        let mut answer = json!({ "runId": run_id });
        // The steps in hand right away (best effort: the run is begun), when they fit an answer.
        let id = str_of(&run, "scenario");
        match self.shelf(wt.as_ref()).scenario(id) {
            Ok(Some(scenario)) => answer["scenario"] = scenario.to_json(),
            Ok(None) => {}
            Err(e) => answer["scenarioError"] = json!(label(&e, LABEL)),
        }
        if json_len(&answer) > PAGE {
            answer["scenario"] = json!(format!(
                "The scenario {id:?} is too long for this answer: read it whole with qa.read_scenario {{ id: {id:?}, runId: {run_id:?} }}, in parts (from set to its next until next is null), before you play it."
            ));
        }
        Ok(answer)
    }

    /// The tool `end_run`: ends a running run, with the cost and a summary when given.
    pub(crate) fn end_run(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(args);
        a.only(&["runId", "state", "costMicros", "summary"])?;
        let state = a.string("state")?;
        if !matches!(state, "done" | "stopped" | "failed") {
            return Err("state must be one of done, stopped, failed".into());
        }
        let cost = a.opt_int("costMicros", 0..=u64::MAX)?;
        let summary = a
            .opt_string("summary")?
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if summary.is_some_and(|s| s.chars().count() > MAX_SUMMARY) {
            return Err(format!("summary is longer than {MAX_SUMMARY} characters"));
        }
        let run_id = a.string("runId")?;
        check_run_id(run_id)?;
        let mut run = self.fresh(self.run_for_agent(run_id, out)?)?;
        match str_of(&run, "state") {
            "running" => {}
            "pending" => {
                return Err(format!("Run {run_id} is pending: call begin_run first."));
            }
            other => return Err(format!("Run {run_id} is already {other}.")),
        }
        run["state"] = json!(state);
        run["endedAt"] = json!((self.sources.now)());
        if let Some(cost) = cost {
            run["costMicros"] = json!(cost);
        }
        if let Some(summary) = summary {
            run["summary"] = json!(summary);
        }
        self.store.save_run(&run)?;
        Self::changed(out);
        Ok(run)
    }

    /// The tool `last_run { scenario? }`: the newest run that was begun (of the scenario, when
    /// given), or null.
    pub(crate) fn last_run(&self, args: &Value) -> Done {
        let a = Args::new(args);
        a.only(&["scenario"])?;
        let scenario = a.opt_string("scenario")?;
        let runs = self.runs_now()?;
        let last = runs.into_iter().find(|r| {
            str_of(r, "state") != "pending" && scenario.is_none_or(|s| str_of(r, "scenario") == s)
        });
        Ok(last.unwrap_or(Value::Null))
    }

    /// `overview {}`: how many runs are active, and the findings by state.
    pub(crate) fn overview(&self, args: &Value) -> Done {
        Args::new(args).only(&[])?;
        let active = self.runs_now()?.iter().filter(|r| active(r)).count();
        let findings = self.store.findings()?;
        let count = |state: &str| {
            findings
                .iter()
                .filter(|f| str_of(f, "state") == state)
                .count()
        };
        Ok(json!({
            "active": active,
            "counts": {
                "new": count("new"),
                "fixing": count("fixing"),
                "fixed": count("fixed"),
                "ignored": count("ignored"),
            },
        }))
    }

    /// `runs { scenario?, limit? }`: the runs, newest first, each with its `findingCount` (the
    /// findings it first found) and `knownCount` (the known ones it met again).
    pub(crate) fn runs(&self, args: &Value) -> Done {
        let a = Args::new(args);
        a.only(&["scenario", "limit"])?;
        let scenario = a.opt_string("scenario")?;
        let limit = a.opt_int("limit", 1..=1000)?.unwrap_or(50) as usize;
        let findings = self.store.findings()?;
        let runs: Vec<Value> = self
            .runs_now()?
            .into_iter()
            .filter(|r| scenario.is_none_or(|s| str_of(r, "scenario") == s))
            .take(limit)
            .map(|mut run| {
                run["findingCount"] = json!(finding_count(&findings, str_of(&run, "id")));
                run["knownCount"] = json!(known_count(&run));
                run
            })
            .collect();
        Ok(json!({ "runs": runs }))
    }
}

/// How many of `findings` belong to run `id`.
pub(crate) fn finding_count(findings: &[Value], id: &str) -> usize {
    findings.iter().filter(|f| str_of(f, "runId") == id).count()
}

/// How many known open findings `run` met again: the ids it keeps, whether or not the finding
/// still exists, so its result never turns to passed later. 0 for a run that has none.
pub(crate) fn known_count(run: &Value) -> usize {
    known_ids(run).count()
}
