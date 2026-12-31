//! What the handlers `moveScenario`, `createScenarioDir`, `renameScenarioDir` and
//! `deleteScenarioDir` and the tool `move_scenario` do. Moving a scenario, or a folder, changes
//! the ids under it: the runs record the scenario's id (`scenario` in `run.json`), so each is
//! rewritten to the new id and the history follows (from a worktree, only when the main checkout
//! has no scenario of the old id). The findings name a run, never a scenario, and are left as
//! they are.

use crate::plugin::Qa;
use crate::scenario::{MAX_NAME, Scenario, slug};
use crate::scenario_dirs::{check_dir, check_scenario_id, dir_of, is_within, join_id, name_of};
use crate::scenario_input::line_of;
use crate::worktree::{Shelf, Worktree};
use papote_plugin_sdk::{Args, Outbox};
use serde_json::{Value, json};

type Done = Result<Value, String>;

impl Qa {
    /// `moveScenario { id, dir?, name? }`: [`Qa::move_in`] the main checkout.
    pub(crate) fn move_scenario(&self, args: &Value, out: &mut Outbox) -> Done {
        self.move_in(&self.shelf(None), args, out)
            .map(|s| s.to_json())
    }

    /// The tool `move_scenario`: [`Qa::move_in`] the folder of the call, `wt` when it works in a
    /// worktree. Answers the scenario with its file and folder ([`Shelf::placed`]).
    pub(crate) fn move_scenario_tool(
        &self,
        args: &Value,
        wt: Option<&Worktree>,
        out: &mut Outbox,
    ) -> Done {
        let shelf = self.shelf(wt);
        let scenario = self.move_in(&shelf, args, out)?;
        shelf.placed(scenario.to_json(), &scenario.id)
    }

    /// The scenario `id` goes to the folder `dir` (`""` is the top), and/or is renamed `name`
    /// (its id is then made of the new name). Without `name` the last part of the id stays.
    /// Answers the scenario with its new id; refuses an id that another scenario has, here or in
    /// the main checkout. Only the files of `shelf`'s folder change: from a worktree, a scenario
    /// it has no copy of is refused, and the runs follow the new id only when the main checkout
    /// has no scenario of the old one (they belong to its scenario until the branch is merged).
    fn move_in(&self, shelf: &Shelf, args: &Value, out: &mut Outbox) -> Result<Scenario, String> {
        let a = Args::new(args);
        a.only(&["id", "dir", "name"])?;
        let id = a.string("id")?;
        check_scenario_id(id)?;
        let (dir, name) = (a.opt_string("dir")?, a.opt_string("name")?);
        if dir.is_none() && name.is_none() {
            return Err("give dir (the new folder), name (the new name) or both".into());
        }
        let store = shelf.target();
        let mut scenario = match store.scenario(id)? {
            Some(scenario) => scenario,
            None if shelf.own.is_some() && self.store.scenario_exists(id)? => {
                return Err(format!(
                    "The scenario {id} is only in the main checkout ({}), which a conversation working in its worktree ({}) does not change: copy it with save_scenario, or ask the person to move it in the QA tab.",
                    self.store.scenario_shown(id)?,
                    shelf.folder()
                ));
            }
            None => return Err(shelf.missing(id)),
        };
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
                store.save_scenario(&scenario)?;
                Self::changed(out);
            }
            return Ok(scenario);
        }
        if shelf.exists(&new_id)? {
            return Err(format!("Another scenario already has the id {new_id}."));
        }
        let old = std::mem::replace(&mut scenario.id, new_id);
        store.save_scenario(&scenario)?;
        store.remove_scenario(&old)?;
        if !self.store.scenario_exists(&old)? {
            self.move_runs(&old, &scenario.id);
        }
        Self::changed(out);
        Ok(scenario)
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
