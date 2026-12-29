//! What the handlers `moveScenario`, `createScenarioDir`, `renameScenarioDir` and
//! `deleteScenarioDir` and the tool `move_scenario` do. Moving a scenario, or a folder, changes
//! the ids under it: the runs record the scenario's id (`scenario` in `run.json`), so each is
//! rewritten to the new id and the history follows. The findings name a run, never a scenario, and
//! are left as they are.

use crate::plugin::Qa;
use crate::run_ops::no_scenario;
use crate::scenario::{MAX_NAME, slug};
use crate::scenario_dirs::{check_dir, check_scenario_id, dir_of, is_within, join_id, name_of};
use crate::scenario_input::line_of;
use papote_plugin_sdk::{Args, Outbox};
use serde_json::{Value, json};

type Done = Result<Value, String>;

impl Qa {
    /// `moveScenario { id, dir?, name? }` and the tool `move_scenario`: the scenario goes to the
    /// folder `dir` (`""` is the top), and/or is renamed `name` (its id is then made of the new
    /// name). Without `name` the last part of the id stays. Answers the scenario with its new id;
    /// refuses an id that another scenario has.
    pub(crate) fn move_scenario(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(args);
        a.only(&["id", "dir", "name"])?;
        let id = a.string("id")?;
        check_scenario_id(id)?;
        let (dir, name) = (a.opt_string("dir")?, a.opt_string("name")?);
        if dir.is_none() && name.is_none() {
            return Err("give dir (the new folder), name (the new name) or both".into());
        }
        let mut scenario = self.store.scenario(id)?.ok_or_else(|| no_scenario(id))?;
        let old_name = scenario.name.clone();
        let dir = dir.unwrap_or_else(|| dir_of(id));
        check_dir(dir)?;
        let last = match name {
            Some(name) => {
                let name = line_of("name", name, MAX_NAME)?;
                let last = slug(&name);
                if last.is_empty() {
                    return Err(
                        "name must hold at least one letter or digit: its id is made of them"
                            .into(),
                    );
                }
                scenario.name = name;
                last
            }
            None => name_of(id).to_owned(),
        };
        let new_id = join_id(dir, &last)?;
        if new_id == id {
            if scenario.name != old_name {
                self.store.save_scenario(&scenario)?;
                Self::changed(out);
            }
            return Ok(scenario.to_json());
        }
        if self.store.scenario_exists(&new_id)? {
            return Err(format!("Another scenario already has the id {new_id}."));
        }
        let old = std::mem::replace(&mut scenario.id, new_id);
        self.store.save_scenario(&scenario)?;
        self.store.remove_scenario(&old)?;
        self.move_runs(&old, &scenario.id);
        Self::changed(out);
        Ok(scenario.to_json())
    }

    /// `createScenarioDir { dir }`: the folder, and the ones above it. Answers `{ dir }`.
    pub(crate) fn create_scenario_dir(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(args);
        a.only(&["dir"])?;
        let dir = a.string("dir")?;
        self.store.create_scenario_dir(dir)?;
        Self::changed(out);
        Ok(json!({ "dir": dir }))
    }

    /// `renameScenarioDir { dir, to }`: the folder, with what is in it, goes to the path `to`
    /// (a rename in place or a move elsewhere); the runs of the scenarios in it follow. Answers
    /// `{ dir }`, the new path.
    pub(crate) fn rename_scenario_dir(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(args);
        a.only(&["dir", "to"])?;
        let (from, to) = (a.string("dir")?, a.string("to")?);
        self.store.rename_scenario_dir(from, to)?;
        self.rewrite_runs(|id| is_within(id, from).then(|| format!("{to}{}", &id[from.len()..])));
        Self::changed(out);
        Ok(json!({ "dir": to }))
    }

    /// `deleteScenarioDir { dir }`: only a folder with nothing in it; otherwise refused, saying
    /// what is in it.
    pub(crate) fn delete_scenario_dir(&mut self, args: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(args);
        a.only(&["dir"])?;
        self.store.delete_scenario_dir(a.string("dir")?)?;
        Self::changed(out);
        Ok(json!({}))
    }
}
