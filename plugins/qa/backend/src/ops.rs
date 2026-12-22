//! What the tools and the handlers do on the stored runs and findings. Each takes the call's
//! arguments, checks them, reads the files again (an edit by hand or by git is kept), and answers
//! JSON or a sentence naming the file and what is wrong. A change ends with the event
//! [`CHANGED`](crate::plugin::CHANGED).

use crate::model::{FINDING_STATES, check_run_id, new_finding, new_run, str_of};
use crate::plugin::{CHANGED, Qa};
use crate::store::SHOWN_DIR;
use papote_plugin_sdk::{Args, Outbox};
use serde_json::{Value, json};

type Done = Result<Value, String>;

fn no_finding(id: &str) -> String {
    format!(
        "No finding has the id {id} in {SHOWN_DIR}/findings.json: it may have been removed with its run."
    )
}

fn open(finding: &Value) -> bool {
    matches!(str_of(finding, "state"), "new" | "fixing")
}

impl Qa {
    pub(crate) fn changed(out: &mut Outbox) {
        out.event(CHANGED, json!({}));
    }

    /// Keeps the newest `keepRuns` runs: deletes the older folders and the findings of them.
    fn prune(&self) -> Result<(), String> {
        let runs = self.store.runs()?;
        let old: Vec<&str> = runs
            .iter()
            .skip(self.keep_runs)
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

    pub(crate) fn begin_run(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let started = (self.sources.now)();
        let id = format!("r{started}{}", (self.sources.run_suffix)());
        let run = new_run(&id, started, args)?;
        if let Some(busy) = self
            .store
            .runs()?
            .iter()
            .find(|r| str_of(r, "state") == "running")
        {
            return Err(format!(
                "Run {} is still running (started at {}): end it with end_run before you begin another.",
                str_of(busy, "id"),
                busy["startedAt"]
            ));
        }
        self.store.save_run(&run)?;
        self.prune()?;
        Self::changed(out);
        Ok(json!({ "runId": id }))
    }

    pub(crate) fn add_finding(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let run_id = Args::new(args).string("runId")?;
        check_run_id(run_id)?;
        let mut run = self.store.run(run_id)?;
        if str_of(&run, "state") != "running" {
            return Err(format!(
                "Run {run_id} is {}, not running: findings are added to a run before end_run.",
                str_of(&run, "state")
            ));
        }
        // Its id is made once it is known to be kept.
        let mut finding = new_finding("", run_id, (self.sources.now)(), args)?;
        let print = str_of(&finding, "fingerprint");
        if self
            .store
            .ignored()?
            .iter()
            .any(|e| str_of(e, "fingerprint") == print)
        {
            return Ok(json!({ "skipped": "ignored" }));
        }
        let mut findings = self.store.findings()?;
        if let Some(same) = findings
            .iter()
            .find(|f| str_of(f, "fingerprint") == print && open(f))
        {
            return Ok(json!({ "skipped": "duplicate", "id": str_of(same, "id") }));
        }
        let id = (self.sources.finding_id)();
        finding["id"] = json!(id);
        findings.push(finding);
        self.store.save_findings(&findings)?;
        if let Some(ids) = run["findingIds"].as_array_mut() {
            ids.push(json!(id));
        }
        self.store.save_run(&run)?;
        Self::changed(out);
        Ok(json!({ "id": id }))
    }

    pub(crate) fn end_run(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(args);
        a.only(&["runId", "state", "costMicros"])?;
        let state = a.string("state")?;
        if !matches!(state, "done" | "stopped" | "failed") {
            return Err("state must be one of done, stopped, failed".into());
        }
        let cost = a.opt_int("costMicros", 0..=u64::MAX)?;
        let mut run = self.store.run(a.string("runId")?)?;
        if str_of(&run, "state") != "running" {
            return Err(format!(
                "Run {} is already {}.",
                str_of(&run, "id"),
                str_of(&run, "state")
            ));
        }
        run["state"] = json!(state);
        run["endedAt"] = json!((self.sources.now)());
        if let Some(cost) = cost {
            run["costMicros"] = json!(cost);
        }
        self.store.save_run(&run)?;
        Self::changed(out);
        Ok(run)
    }

    pub(crate) fn last_run(&self, args: &Value) -> Done {
        Args::new(args).only(&[])?;
        Ok(self.store.runs()?.into_iter().next().unwrap_or(Value::Null))
    }

    /// The findings, newest first.
    fn newest_first(&self) -> Result<Vec<Value>, String> {
        let mut findings = self.store.findings()?;
        findings.reverse();
        findings.sort_by_key(|f| std::cmp::Reverse(f["createdAt"].as_u64()));
        Ok(findings)
    }

    pub(crate) fn list_findings(&self, args: &Value) -> Done {
        let a = Args::new(args);
        a.only(&["state"])?;
        let state = a.opt_string("state")?;
        if let Some(s) = state
            && !FINDING_STATES.contains(&s)
        {
            return Err(format!(
                "state must be one of {}",
                FINDING_STATES.join(", ")
            ));
        }
        let all = self.newest_first()?;
        let shown: Vec<Value> = all
            .into_iter()
            .filter(|f| state.is_none_or(|s| str_of(f, "state") == s))
            .collect();
        Ok(json!({ "findings": shown }))
    }

    pub(crate) fn overview(&self, args: &Value) -> Done {
        Args::new(args).only(&[])?;
        let runs = self.store.runs()?;
        let running = runs.iter().find(|r| str_of(r, "state") == "running");
        let last = runs.iter().find(|r| str_of(r, "state") != "running");
        let findings = self.store.findings()?;
        let count = |state: &str| {
            findings
                .iter()
                .filter(|f| str_of(f, "state") == state)
                .count()
        };
        Ok(json!({
            "lastRun": last,
            "running": running,
            "counts": {
                "new": count("new"),
                "fixing": count("fixing"),
                "fixed": count("fixed"),
                "ignored": count("ignored"),
            },
        }))
    }

    pub(crate) fn runs(&self, args: &Value) -> Done {
        let a = Args::new(args);
        a.only(&["limit"])?;
        let limit = a.opt_int("limit", 1..=1000)?.unwrap_or(50) as usize;
        let findings = self.store.findings()?;
        let runs: Vec<Value> = self
            .store
            .runs()?
            .into_iter()
            .take(limit)
            .map(|mut run| {
                let id = str_of(&run, "id").to_owned();
                let n = findings.iter().filter(|f| str_of(f, "runId") == id).count();
                run["findingCount"] = json!(n);
                run
            })
            .collect();
        Ok(json!({ "runs": runs }))
    }

    pub(crate) fn findings(&self, args: &Value) -> Done {
        Args::new(args).only(&[])?;
        Ok(json!({ "findings": self.newest_first()? }))
    }

    /// Changes finding `id` with `change`, saves the file and answers the finding.
    fn change_finding(
        &self,
        id: &str,
        change: impl FnOnce(&mut Value) -> Result<(), String>,
    ) -> Done {
        let mut findings = self.store.findings()?;
        let at = findings
            .iter()
            .position(|f| str_of(f, "id") == id)
            .ok_or_else(|| no_finding(id))?;
        change(&mut findings[at])?;
        self.store.save_findings(&findings)?;
        Ok(findings.swap_remove(at))
    }

    pub(crate) fn ignore(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(args);
        a.only(&["id", "reason"])?;
        let reason = a.string("reason")?.trim();
        if !(1..=500).contains(&reason.chars().count()) {
            return Err("reason must be 1 to 500 characters".into());
        }
        let now = (self.sources.now)();
        let mut ignored = self.store.ignored()?;
        let finding = self.change_finding(a.string("id")?, |f| {
            f["state"] = json!("ignored");
            let print = str_of(f, "fingerprint").to_owned();
            ignored.retain(|e| str_of(e, "fingerprint") != print);
            ignored.push(json!({
                "fingerprint": print,
                "title": str_of(f, "title"),
                "kind": str_of(f, "kind"),
                "reason": reason,
                "ignoredAt": now,
            }));
            Ok(())
        })?;
        self.store.save_ignored(&ignored)?;
        Self::changed(out);
        Ok(finding)
    }

    pub(crate) fn restore(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(args);
        a.only(&["id"])?;
        let mut ignored = self.store.ignored()?;
        let finding = self.change_finding(a.string("id")?, |f| {
            if str_of(f, "state") != "ignored" {
                return Err(format!("Finding {} is not ignored.", str_of(f, "id")));
            }
            f["state"] = json!("new");
            let print = str_of(f, "fingerprint").to_owned();
            ignored.retain(|e| str_of(e, "fingerprint") != print);
            Ok(())
        })?;
        self.store.save_ignored(&ignored)?;
        Self::changed(out);
        Ok(finding)
    }

    pub(crate) fn mark_fixing(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(args);
        a.only(&["id", "conversation"])?;
        let conversation = a.get("conversation").ok_or("conversation is required")?;
        let c = Args::new(conversation);
        c.object()
            .map_err(|_| "conversation must be { id, title }")?;
        c.only_for(&["id", "title"], "a conversation")?;
        let (cid, title) = (c.string("id")?.trim(), c.string("title")?.trim());
        if cid.is_empty() || cid.chars().count() > 200 || title.chars().count() > 300 {
            return Err(
                "conversation needs an id (up to 200 characters) and a title (up to 300)".into(),
            );
        }
        let finding = self.change_finding(a.string("id")?, |f| {
            refuse_ignored(f)?;
            f["state"] = json!("fixing");
            f["fixConversation"] = json!({ "id": cid, "title": title });
            Ok(())
        })?;
        Self::changed(out);
        Ok(finding)
    }

    pub(crate) fn mark_fixed(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(args);
        a.only(&["id"])?;
        let finding = self.change_finding(a.string("id")?, |f| {
            refuse_ignored(f)?;
            f["state"] = json!("fixed");
            Ok(())
        })?;
        Self::changed(out);
        Ok(finding)
    }

    /// The tool `mark_fixed { id, runId }`: run `runId`, still running, rechecked finding `id`
    /// (new or fixing) and it no longer happens.
    pub(crate) fn mark_fixed_in_run(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(args);
        a.only(&["id", "runId"])?;
        let run_id = a.string("runId")?;
        check_run_id(run_id)?;
        let run = self.store.run(run_id)?;
        if str_of(&run, "state") != "running" {
            return Err(format!(
                "Run {run_id} is {}, not running: a finding is marked fixed by the run that rechecked it, before end_run.",
                str_of(&run, "state")
            ));
        }
        let now = (self.sources.now)();
        let finding = self.change_finding(a.string("id")?, |f| {
            match str_of(f, "state") {
                "ignored" => {
                    return Err(format!(
                        "Finding {} is ignored: the person chose to ignore it, so it is not marked fixed.",
                        str_of(f, "id")
                    ));
                }
                "fixed" => {
                    return Err(format!("Finding {} is already fixed.", str_of(f, "id")));
                }
                _ => {}
            }
            f["state"] = json!("fixed");
            f["fixedAt"] = json!(now);
            f["fixedInRun"] = json!(run_id);
            Ok(())
        })?;
        Self::changed(out);
        Ok(finding)
    }
}

fn refuse_ignored(finding: &Value) -> Result<(), String> {
    if str_of(finding, "state") == "ignored" {
        Err(format!(
            "Finding {} is ignored: restore it first.",
            str_of(finding, "id")
        ))
    } else {
        Ok(())
    }
}
