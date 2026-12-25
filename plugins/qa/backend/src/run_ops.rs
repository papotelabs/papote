//! What the handlers and the tools do on the runs. A run is made `pending` by the tab (`createRun`)
//! with the agent's task, begun by the agent (`begin_run`) and ended by it (`end_run`); several may
//! be pending or running at once. A pending run the agent never began, for more than
//! [`PENDING_MINUTES`], is a failed one ([`Qa::runs_now`] says so and saves it); a running run
//! whose agent's turn ended without `end_run` is a stopped one ([`crate::run_watch`]). Like
//! [`crate::ops`], each reads the files again and ends a change with the event
//! [`CHANGED`](crate::plugin::CHANGED).

use crate::model::{Begin, check_run_id, conversation, pending_run, str_of};
use crate::plugin::Qa;
use crate::prompt::task;
use crate::run_watch::{AGENT_AT, caller_ref, resumable};
use crate::scenario::Scenario;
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

    /// Keeps the newest `keepRuns` runs: deletes the older folders and the findings of them. A
    /// pending or a running run is never deleted, nor one whose agent may still come back to it
    /// ([`resumable`]).
    pub(crate) fn prune(&self) -> Result<(), String> {
        let runs = self.runs_now()?;
        let now = (self.sources.now)();
        let old: Vec<&str> = runs
            .iter()
            .skip(self.keep_runs)
            .filter(|r| !active(r) && !resumable(r, now))
            .map(|r| str_of(r, "id"))
            .collect();
        if old.is_empty() {
            return Ok(());
        }
        let mut findings = self.store.findings()?;
        let before = findings.len();
        findings.retain(|f| !old.contains(&str_of(f, "runId")));
        if findings.len() != before {
            self.store.save_findings(&findings)?;
        }
        old.iter().try_for_each(|id| self.store.remove_run(id))
    }

    /// Saves a new pending run of `scenario`, of the batch `batch` when it is one.
    pub(crate) fn new_pending(
        &mut self,
        scenario: &Scenario,
        batch: Option<&str>,
    ) -> Result<Value, String> {
        let started = (self.sources.now)();
        let id = format!("r{started}{}", (self.sources.run_suffix)());
        let mut run = pending_run(&id, started, &scenario.id, &scenario.name);
        if let Some(batch) = batch {
            run["batch"] = json!(batch);
        }
        self.store.save_run(&run)?;
        Ok(run)
    }

    /// `createRun { scenario }`: a pending run, its conversation's title and the agent's task.
    pub(crate) fn create_run(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(args);
        a.only(&["scenario"])?;
        let id = a.string("scenario")?;
        let scenario = self.store.scenario(id)?.ok_or_else(|| no_scenario(id))?;
        let run = self.new_pending(&scenario, None)?;
        self.prune()?;
        Self::changed(out);
        Ok(json!({
            "runId": str_of(&run, "id"),
            "title": format!("QA: {}", scenario.name),
            "task": task(&self.settings, str_of(&run, "id"), &scenario),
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
    pub(crate) fn begin_run(&mut self, args: &Value, caller: &Value, out: &mut Outbox) -> Done {
        let begin = Begin::from_args(args)?;
        let mut run = match (&begin.run_id, &begin.scenario) {
            (Some(id), _) => {
                check_run_id(id)?;
                let run = self.fresh(self.store.run(id)?)?;
                if str_of(&run, "state") != "pending" {
                    return Err(format!(
                        "Run {id} is {}, not pending: only a run the tab created, and nobody began, is begun.",
                        str_of(&run, "state")
                    ));
                }
                run
            }
            (None, Some(id)) => {
                let scenario = self.store.scenario(id)?.ok_or_else(|| no_scenario(id))?;
                self.new_pending(&scenario, None)?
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
        self.prune()?;
        Self::changed(out);
        let mut answer = json!({ "runId": str_of(&run, "id") });
        // The steps in hand right away (best effort: the run is begun).
        match self.store.scenario(str_of(&run, "scenario")) {
            Ok(Some(scenario)) => answer["scenario"] = scenario.to_json(),
            Ok(None) => {}
            Err(e) => answer["scenarioError"] = json!(e),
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

    /// `runs { scenario?, limit? }`: the runs, newest first, each with its `findingCount`.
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
