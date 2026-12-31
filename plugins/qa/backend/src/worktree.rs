//! Where an agent's scenario tools work: the main checkout, or its conversation's own Git worktree.
//!
//! **Which folder.** The core names, on every tool call, the caller's working folder in
//! `_meta["papote/workingFolder"]` (its conversation's own worktree, shared by the conversations
//! that work in the caller's folder; else the workspace folder) and the workspace folder in
//! `_meta["papote/workspaceFolder"]`, both absolute host paths (the SDK's [`WORKING_FOLDER_META`]
//! and [`WORKSPACE_FOLDER_META`]). The SDK's [`names_within`] places the one in the other. The
//! workspace folder itself, or no working folder named (the tab's handlers), is the main checkout;
//! a folder of Papote's worktrees, [`WORK`]`/<name>`, is reached in the component under the grant
//! `files.write:${workspace}/.papote/work` as `/workspace/.papote/work/<name>`. Anything else is
//! refused, never replaced by the main checkout: no workspace folder named, a folder outside the
//! workspace, elsewhere in it or deeper in a worktree, a name that is not a plain folder name, a
//! worktree that is gone or that the grant does not reach. Nothing an agent writes is read for
//! this: only the core's `_meta`.
//!
//! **What is where.** A worktree keeps its scenarios in its own `.papote/qa/scenarios/`
//! ([`Shelf`]): the scenario tools read its copy first, then the main checkout's, and write there.
//! Runs, findings and evidence always stay in the main checkout's `.papote/qa/`, where the tab
//! reads them. A run the tab made (`createRun`, `createBatch`) plays what the tab shows, the main
//! checkout's copy: `begin_run { runId }`, `read_batch` and `read_scenario { runId }` of such a
//! run never look at the worktree, so they need neither it nor its grant ([`Here`] resolves the
//! worktree only when a tool asks). A run an agent begins itself from a worktree notes it in
//! [`WORKTREE`] when it plays the worktree's copy.

use crate::scenario::Scenario;
use crate::scenario_store::Listing;
use crate::store::{SHOWN_DIR, Store};
use papote_plugin_sdk::folders::names_within;
use papote_plugin_sdk::{WORKING_FOLDER_META, WORKSPACE_FOLDER_META};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Where Papote's worktrees are, relative to the workspace folder.
pub const WORK: &str = ".papote/work";

/// The key of a run an agent began from its worktree, playing that worktree's copy of the
/// scenario: the worktree, relative to the workspace folder. Absent: the main checkout's copy
/// (every run the tab made). A scenario only in a worktree is listed by the tab once merged.
pub const WORKTREE: &str = "worktree";

/// A conversation's own worktree, for its scenarios.
pub struct Worktree {
    /// Its `.papote/qa` folder, as a store of scenarios only.
    pub(crate) store: Store,
    /// The worktree, relative to the workspace folder: `.papote/work/<name>`.
    pub(crate) rel: String,
}

/// A tool call's place, from the core's `_meta`: its worktree is found only when asked, so a tool
/// that works on the main checkout alone is never refused for a worktree it does not use.
pub(crate) struct Here<'a> {
    pub(crate) meta: &'a Value,
    pub(crate) work: PathBuf,
}

impl Here<'_> {
    /// The call's worktree ([`worktree_of`]): `None` for the main checkout.
    pub(crate) fn worktree(&self) -> Result<Option<Worktree>, String> {
        worktree_of(self.meta, &self.work)
    }
}

/// A meta value as a path: `None` when absent or empty, an error when it is not a text.
fn meta_path<'a>(meta: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    match &meta[key] {
        Value::Null => Ok(None),
        Value::String(text) if text.trim().is_empty() => Ok(None),
        Value::String(text) => Ok(Some(text)),
        _ => Err(refused(&format!("the call's {key} is not a path"))),
    }
}

fn refused(why: &str) -> String {
    format!(
        "QA cannot tell where this conversation keeps its scenarios: {why}. It does not fall back to the main checkout's {SHOWN_DIR}."
    )
}

/// Whether `name` is a plain folder name: no separator, drive, control character, `.` or `..`.
fn plain(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && !name
            .chars()
            .any(|c| matches!(c, '/' | '\\' | ':') || c.is_control())
}

/// The worktree a tool call works in, from the core's `_meta`: `None` for the main checkout.
/// `work` is the folder of the worktrees as the component reaches it (`/workspace/.papote/work`).
pub(crate) fn worktree_of(meta: &Value, work: &Path) -> Result<Option<Worktree>, String> {
    let Some(working) = meta_path(meta, WORKING_FOLDER_META)? else {
        return Ok(None);
    };
    let workspace = meta_path(meta, WORKSPACE_FOLDER_META)?.ok_or_else(|| {
        refused(&format!(
            "the call works in {working} but does not say where the workspace folder is"
        ))
    })?;
    let Some(names) = names_within(workspace, working).map_err(|e| refused(&e))? else {
        return Ok(None);
    };
    let name = match names.as_slice() {
        [papote, work, name] if papote == ".papote" && work == "work" && plain(name) => name,
        _ => {
            return Err(refused(&format!(
                "its working folder {working} is not one of Papote's worktrees ({WORK}/<name>)"
            )));
        }
    };
    let rel = format!("{WORK}/{name}");
    let dir = work.join(name);
    match std::fs::symlink_metadata(&dir) {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
        Ok(_) => return Err(refused(&format!("its worktree {rel} is not a folder"))),
        Err(e) => {
            return Err(refused(&format!(
                "its worktree {rel} cannot be reached ({e}): it may have been removed, or the QA plugin lacks the permission files.write:${{workspace}}/{WORK}"
            )));
        }
    }
    let store = Store::shown_as(dir.join(".papote").join("qa"), format!("{rel}/{SHOWN_DIR}"));
    Ok(Some(Worktree { store, rel }))
}

impl crate::plugin::Qa {
    /// The scenarios as a call sees them: the main checkout's, and over them `own`'s.
    pub(crate) fn shelf<'a>(&'a self, own: Option<&'a Worktree>) -> Shelf<'a> {
        Shelf {
            main: &self.store,
            own,
        }
    }

    /// The worktree whose copy of its scenario `run` plays: `None`, the main checkout's, for a run
    /// with no [`WORKTREE`] (every run the tab made), without looking at the call's worktree;
    /// else the call's, which must be that one.
    pub(crate) fn run_worktree(
        &self,
        run: &Value,
        here: &Here,
    ) -> Result<Option<Worktree>, String> {
        let Some(rel) = run[WORKTREE].as_str() else {
            return Ok(None);
        };
        match here.worktree()? {
            Some(wt) if wt.rel == rel => Ok(Some(wt)),
            _ => Err(format!(
                "Run {} plays the copy of its scenario in the worktree {rel}, which this conversation does not work in: read it from a conversation working there.",
                crate::model::str_of(run, "id")
            )),
        }
    }

    /// The folder of the worktrees as the component reaches it: `work` beside the QA folder, in
    /// `.papote` (`/workspace/.papote/work`).
    pub(crate) fn work_dir(&self) -> PathBuf {
        match self.store.dir.parent() {
            Some(papote) => papote.join("work"),
            None => PathBuf::from(WORK),
        }
    }
}

/// The scenarios as one call sees them: the main checkout's, and over them its worktree's.
pub(crate) struct Shelf<'a> {
    pub(crate) main: &'a Store,
    pub(crate) own: Option<&'a Worktree>,
}

impl Shelf<'_> {
    /// The scenario `id`: the worktree's copy when it has one, else the main checkout's.
    pub(crate) fn scenario(&self, id: &str) -> Result<Option<Scenario>, String> {
        Ok(self.located(id)?.map(|(scenario, _)| scenario))
    }

    /// [`Shelf::scenario`], with the worktree it was read from (`None`: the main checkout).
    pub(crate) fn located(&self, id: &str) -> Result<Option<(Scenario, Option<&str>)>, String> {
        if let Some(own) = self.own
            && let Some(scenario) = own.store.scenario(id)?
        {
            return Ok(Some((scenario, Some(own.rel.as_str()))));
        }
        Ok(self.main.scenario(id)?.map(|scenario| (scenario, None)))
    }

    /// Whether a scenario has the id `id`, in the worktree or the main checkout.
    pub(crate) fn exists(&self, id: &str) -> Result<bool, String> {
        if let Some(own) = self.own
            && own.store.scenario_exists(id)?
        {
            return Ok(true);
        }
        self.main.scenario_exists(id)
    }

    /// Every scenario: the worktree's, and the main checkout's that it has no copy of; the
    /// problems and the folders of both.
    pub(crate) fn listing(&self) -> Result<Listing, String> {
        let mut found = self.main.scenarios()?;
        let Some(own) = self.own else {
            return Ok(found);
        };
        let mine = own.store.scenarios()?;
        found
            .scenarios
            .retain(|s| !mine.scenarios.iter().any(|m| m.id == s.id));
        found.scenarios.extend(mine.scenarios);
        found.problems.extend(mine.problems);
        found.dirs.extend(mine.dirs);
        found.sort();
        Ok(found)
    }

    /// Where a scenario is written: the worktree's folder, else the main checkout's.
    pub(crate) fn target(&self) -> &Store {
        self.own.map_or(self.main, |own| &own.store)
    }

    /// The folder this call works in, relative to the workspace folder: `.` for the main checkout.
    pub(crate) fn folder(&self) -> &str {
        self.own.map_or(".", |own| own.rel.as_str())
    }

    /// `row`, the scenario `id` just written, with the file's path and the folder it is in.
    pub(crate) fn placed(&self, mut row: Value, id: &str) -> Result<Value, String> {
        row["file"] = json!(self.target().scenario_shown(id)?);
        row["folder"] = json!(self.folder());
        Ok(row)
    }

    /// The refusal for an id no scenario has.
    pub(crate) fn missing(&self, id: &str) -> String {
        match self.own {
            None => crate::run_ops::no_scenario(id),
            Some(own) => format!(
                "No scenario has the id {id}, neither in this conversation's worktree ({}/scenarios) nor in the main checkout ({SHOWN_DIR}/scenarios).",
                own.store.shown_dir
            ),
        }
    }
}

#[cfg(test)]
#[path = "worktree_tests.rs"]
mod tests;
