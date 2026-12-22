//! What the handlers `scenarios`, `saveScenario` and `deleteScenario` and the tools
//! `list_scenarios` and `save_scenario` do on the scenario files ([`crate::scenario_store`]). A
//! scenario's runs and findings are not touched by its deletion; a rename moves its runs to the
//! new id, so its last result follows it.

use crate::model::str_of;
use crate::plugin::Qa;
use crate::run_ops::{finding_count, no_scenario};
use crate::scenario::{Input, Scenario, check_id};
use papote_plugin_sdk::{Args, Outbox};
use serde_json::{Value, json};

type Done = Result<Value, String>;

/// What the last run of a scenario says, as the list shows it.
fn last_result(run: &Value, findings: &[Value]) -> Value {
    let mut last = json!({
        "runId": str_of(run, "id"),
        "state": str_of(run, "state"),
        "findingCount": finding_count(findings, str_of(run, "id")),
        "startedAt": run["startedAt"],
    });
    if let Some(ended) = run.get("endedAt").filter(|e| e.is_u64()) {
        last["endedAt"] = ended.clone();
    }
    last
}

impl Qa {
    /// The scenarios by name, each with the result of its newest run, and the files that could
    /// not be read.
    pub(crate) fn scenario_list(&self) -> Done {
        let (scenarios, problems) = self.store.scenarios()?;
        let runs = self.runs_now()?;
        let findings = self.store.findings()?;
        let rows: Vec<Value> = scenarios
            .iter()
            .map(|s| {
                let mut row = s.to_json();
                let last = runs.iter().find(|r| str_of(r, "scenario") == s.id);
                row["last"] = last.map_or(Value::Null, |r| last_result(r, &findings));
                row
            })
            .collect();
        Ok(json!({ "scenarios": rows, "problems": problems }))
    }

    /// `scenarios {}`.
    pub(crate) fn scenarios(&self, args: &Value) -> Done {
        Args::new(args).only(&[])?;
        self.scenario_list()
    }

    /// Writes `scenario`, which replaces the file `old` when it is another (a rename). Refuses an
    /// id that another scenario has.
    fn write_scenario(&mut self, old: Option<&str>, scenario: Scenario, out: &mut Outbox) -> Done {
        if old != Some(&scenario.id) && self.store.scenario_exists(&scenario.id)? {
            return Err(format!(
                "Another scenario already has the id {} (the id is made of the name): give this one another name.",
                scenario.id
            ));
        }
        self.store.save_scenario(&scenario)?;
        if let Some(old) = old.filter(|old| *old != scenario.id) {
            self.store.remove_scenario(old)?;
            self.move_runs(old, &scenario.id);
        }
        Self::changed(out);
        Ok(scenario.to_json())
    }

    /// The runs of scenario `from` are the runs of `to` (best effort: the scenario is saved).
    fn move_runs(&self, from: &str, to: &str) {
        let runs = self.store.runs().unwrap_or_default();
        for mut run in runs.into_iter().filter(|r| str_of(r, "scenario") == from) {
            run["scenario"] = json!(to);
            if let Err(e) = self.store.save_run(&run) {
                eprintln!("{e}");
            }
        }
    }

    /// `saveScenario`: a new scenario, or the scenario `id` edited or renamed. Whoever saves it
    /// is the person: `proposedBy` is dropped.
    pub(crate) fn save_scenario_handler(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let input = Input::from_args(args, true)?;
        let old = input.id.clone();
        if let Some(id) = &old {
            check_id(id)?;
            if !self.store.scenario_exists(id)? {
                return Err(no_scenario(id));
            }
        }
        let scenario = input.into_scenario(false)?;
        self.write_scenario(old.as_deref(), scenario, out)
    }

    /// `deleteScenario { id }`: its file only.
    pub(crate) fn delete_scenario(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(args);
        a.only(&["id"])?;
        self.store.remove_scenario(a.string("id")?)?;
        Self::changed(out);
        Ok(json!({}))
    }

    /// The tool `save_scenario`: a new scenario the agent proposes (`proposedBy: agent`); never
    /// over an existing one.
    pub(crate) fn save_scenario_tool(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let scenario = Input::from_args(args, false)?.into_scenario(true)?;
        self.write_scenario(None, scenario, out)
    }
}
