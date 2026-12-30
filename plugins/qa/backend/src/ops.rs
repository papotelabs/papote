//! What the tools and the handlers do on the stored findings (the runs' are in
//! [`crate::run_ops`]). Each takes the call's arguments, checks them, reads the files again (an
//! edit by hand or by git is kept), and answers JSON or a sentence naming the file and what is
//! wrong. A change ends with the event [`CHANGED`](crate::plugin::CHANGED).

use crate::model::{FINDING_STATES, check_run_id, conversation, new_finding, str_of};
use crate::plugin::{CHANGED, Qa};
use crate::run_ops::known_ids;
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

    /// The tool `add_finding`: a finding of a running run. A problem already reported and still
    /// open is not stored twice: when another run first found it, its id is kept on this run
    /// (`knownFindingIds`, once), which so fails with it.
    pub(crate) fn add_finding(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let run_id = Args::new(args).string("runId")?;
        check_run_id(run_id)?;
        let mut run = self.run_for_agent(run_id, out)?;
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
            let id = str_of(same, "id");
            if str_of(same, "runId") == run_id {
                return Ok(json!({ "skipped": "duplicate", "id": id }));
            }
            if !known_ids(&run).any(|k| k == id) {
                let mut known: Vec<Value> = run["knownFindingIds"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                known.push(json!(id));
                run["knownFindingIds"] = json!(known);
                self.store.save_run(&run)?;
                Self::changed(out);
            }
            return Ok(json!({ "skipped": "duplicate", "id": id, "known": true }));
        }
        let evidence = finding["evidence"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let warning =
            self.store
                .check_finding_evidence(str_of(&finding, "kind"), run_id, evidence)?;
        let id = (self.sources.finding_id)();
        finding["id"] = json!(id);
        findings.push(finding);
        self.store.save_findings(&findings)?;
        if let Some(ids) = run["findingIds"].as_array_mut() {
            ids.push(json!(id));
        }
        self.store.save_run(&run)?;
        Self::changed(out);
        Ok(match warning {
            Some(warning) => json!({ "id": id, "warning": warning }),
            None => json!({ "id": id }),
        })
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

    /// `findings {}`: every finding, newest first.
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
        let conversation = conversation(&a)?;
        let finding = self.change_finding(a.string("id")?, |f| {
            refuse_ignored(f)?;
            f["state"] = json!("fixing");
            f["fixConversation"] = conversation;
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
        let run = self.run_for_agent(run_id, out)?;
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
