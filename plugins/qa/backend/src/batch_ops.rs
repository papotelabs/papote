//! `createBatch`: several scenarios run by one conversation. Like `createRun`, it writes the runs
//! `pending` and answers the agent's task; the tab then attaches the one conversation to each run.

use crate::model::str_of;
use crate::plugin::Qa;
use crate::prompt_batch::batch_task;
use crate::run_ops::no_scenario;
use crate::scenario::Scenario;
use papote_plugin_sdk::{Args, Outbox};
use serde_json::{Value, json};

/// The most scenarios in one batch: the tab's "Run all" cap (`RUN_ALL_MAX` in `shared/types.ts`).
pub const MAX_BATCH: usize = 10;

/// The scenario ids of `createBatch`'s args: 2 to [`MAX_BATCH`] distinct texts.
fn ids_of(args: &Value) -> Result<Vec<&str>, String> {
    let a = Args::new(args);
    a.only(&["scenarios"])?;
    let list = a
        .get("scenarios")
        .ok_or("scenarios is required")?
        .as_array()
        .ok_or("scenarios must be a list of scenario ids")?;
    let ids = list
        .iter()
        .map(|v| {
            v.as_str()
                .ok_or_else(|| "scenarios must be a list of scenario ids".to_owned())
        })
        .collect::<Result<Vec<&str>, String>>()?;
    if ids.len() < 2 {
        return Err(format!(
            "a batch needs at least 2 scenarios, got {}: use createRun for one",
            ids.len()
        ));
    }
    if ids.len() > MAX_BATCH {
        return Err(format!(
            "a batch holds {MAX_BATCH} scenarios at most, got {}",
            ids.len()
        ));
    }
    if let Some(i) = (1..ids.len()).find(|&i| ids[..i].contains(&ids[i])) {
        return Err(format!("the scenario {} is listed twice", ids[i]));
    }
    Ok(ids)
}

impl Qa {
    /// `createBatch { scenarios }`: one pending run per scenario, all with the same `batch` id,
    /// and `{ runIds, task, title }`, the run ids in the order of `scenarios`.
    pub(crate) fn create_batch(&mut self, args: &Value, out: &mut Outbox) -> Result<Value, String> {
        let ids = ids_of(args)?;
        // Every id is checked before any run is written.
        let scenarios: Vec<Scenario> = ids
            .iter()
            .map(|id| self.store.scenario(id)?.ok_or_else(|| no_scenario(id)))
            .collect::<Result<_, String>>()?;
        let batch = format!("b{}{}", (self.sources.now)(), (self.sources.run_suffix)());
        let mut runs = Vec::with_capacity(scenarios.len());
        for scenario in &scenarios {
            let made = self.new_pending(scenario, Some(&batch));
            match made {
                Ok(run) => runs.push(run),
                Err(e) => {
                    // A batch is all or nothing: the runs already written go.
                    for run in &runs {
                        let _ = self.store.remove_run(str_of(run, "id"));
                    }
                    return Err(e);
                }
            }
        }
        self.prune()?;
        Self::changed(out);
        let run_ids: Vec<&str> = runs.iter().map(|r| str_of(r, "id")).collect();
        let pairs: Vec<(&str, &Scenario)> = run_ids.iter().copied().zip(&scenarios).collect();
        Ok(json!({
            "runIds": run_ids,
            "title": format!("QA: {} scenarios", scenarios.len()),
            "task": batch_task(&self.settings, &pairs),
        }))
    }
}
