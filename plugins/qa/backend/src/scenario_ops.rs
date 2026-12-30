//! What the handlers `scenarios`, `saveScenario` and `deleteScenario` and the tools
//! `list_scenarios` and `save_scenario` do on the scenario files ([`crate::scenario_store`]). A
//! scenario's runs and findings are not touched by its deletion; a rename moves its runs to the
//! new id, so its last result follows it.

use crate::model::str_of;
use crate::paging::{PAGE, json_len, text_part, version};
use crate::plugin::Qa;
use crate::prompt::{LABEL, label};
use crate::run_ops::{finding_count, known_count, no_scenario};
use crate::scenario::{Input, Scenario};
use crate::scenario_dirs::{check_scenario_id, dir_of};
use crate::scenario_store::Listing;
use papote_plugin_sdk::{Args, Outbox};
use serde_json::{Value, json};

type Done = Result<Value, String>;

/// What the last run of a scenario says, as the list shows it.
fn last_result(run: &Value, findings: &[Value]) -> Value {
    let mut last = json!({
        "runId": str_of(run, "id"),
        "state": str_of(run, "state"),
        "findingCount": finding_count(findings, str_of(run, "id")),
        "knownCount": known_count(run),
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
        let Listing {
            scenarios,
            problems,
            dirs,
        } = self.store.scenarios()?;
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
        Ok(json!({ "scenarios": rows, "problems": problems, "dirs": dirs }))
    }

    /// `scenarios {}`: the whole list, for the views.
    pub(crate) fn scenarios(&self, args: &Value) -> Done {
        Args::new(args).only(&[])?;
        self.scenario_list()
    }

    /// The tool `list_scenarios`: the list with no goal, steps or expected text, so that
    /// hundreds of scenarios fit an answer. `read_scenario` gives one whole.
    pub(crate) fn list_scenarios_tool(&self, args: &Value) -> Done {
        Args::new(args).only(&[])?;
        let mut list = self.scenario_list()?;
        if let Some(rows) = list["scenarios"].as_array_mut() {
            for row in rows {
                if let Some(row) = row.as_object_mut() {
                    for field in ["goal", "steps", "expected"] {
                        row.remove(field);
                    }
                }
            }
        }
        Ok(list)
    }

    /// The tool `read_scenario { id, from? }`: one scenario whole, with its last run. When that
    /// answer would be longer than [`PAGE`], or `from` is given, a part of its file's text
    /// ([`Scenario::render`]) from character `from`: `{ id, name, script, text, from, next,
    /// length, version }`, the parts joined giving the text back exactly while `version` (of the
    /// whole text, [`version`]) stays the same: another one means the file was edited meanwhile.
    pub(crate) fn read_scenario(&self, args: &Value) -> Done {
        let a = Args::new(args);
        a.only(&["id", "from"])?;
        let id = a.string("id")?;
        check_scenario_id(id)?;
        let from = a.opt_int("from", 0..=u64::from(u32::MAX))?;
        let scenario = self.store.scenario(id)?.ok_or_else(|| no_scenario(id))?;
        let mut row = scenario.to_json();
        let runs = self.runs_now()?;
        row["last"] = match runs.iter().find(|r| str_of(r, "scenario") == id) {
            Some(r) => last_result(r, &self.store.findings()?),
            None => Value::Null,
        };
        if from.is_none() && json_len(&row) <= PAGE {
            return Ok(row);
        }
        let text = scenario.render();
        let from = from.unwrap_or_default() as usize;
        let (name, script) = (label(&scenario.name, LABEL), label(&scenario.script, LABEL));
        let version = version(&text);
        text_part(&text, from, |part, next| {
            json!({
                "id": id, "name": name, "script": script, "text": part,
                "from": from, "next": next, "length": text.chars().count(), "version": version,
            })
        })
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
    pub(crate) fn move_runs(&self, from: &str, to: &str) {
        self.rewrite_runs(|id| (id == from).then(|| to.to_owned()));
    }

    /// Each run whose scenario id `new_id` answers `Some` for gets that id (best effort).
    pub(crate) fn rewrite_runs(&self, new_id: impl Fn(&str) -> Option<String>) {
        let runs = self.store.runs().unwrap_or_default();
        for mut run in runs {
            let Some(to) = new_id(str_of(&run, "scenario")) else {
                continue;
            };
            run["scenario"] = json!(to);
            if let Err(e) = self.store.save_run(&run) {
                eprintln!("{e}");
            }
        }
    }

    /// `saveScenario`: a new scenario, or the scenario `id` edited or renamed. Whoever saves it
    /// is the person: `proposedBy` is dropped.
    pub(crate) fn save_scenario_handler(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let mut input = Input::from_args(args, true)?;
        let old = input.id.clone();
        if let Some(id) = &old {
            check_scenario_id(id)?;
            // Saved with no `dir`, a scenario stays in its folder.
            input.dir.get_or_insert_with(|| dir_of(id).to_owned());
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
