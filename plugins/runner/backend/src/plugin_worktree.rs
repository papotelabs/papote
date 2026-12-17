//! Where an agent's start of a `worktree` script runs ([`crate::worktree`]): in the agent's own
//! working folder when it is one strictly inside the workspace, under a run name of its own.

use super::{Runner, refused};
use crate::core::now_ms;
use crate::file::Scripts;
use crate::script::Script;
use crate::worktree::{Place, place, run_cwd, run_name};
use papote_plugin_sdk::{RpcError, WORKING_FOLDER_META, WORKSPACE_FOLDER_META};
use serde_json::Value;

/// A worktree run's place: the core's name for it, and its folder relative to the workspace.
pub(super) struct Placed {
    pub name: String,
    pub cwd: String,
}

impl Runner {
    /// Where `script` runs for a tool call whose `_meta` is `meta` (`None` for the tab, which acts
    /// for the person in the workspace folder): `None` as written (not a `worktree` script, no
    /// working folder named, or the workspace folder itself), else its [`Placed`], whose name is
    /// noted so the core's records of it are labelled. Refused (`worktree`), a `worktree` script
    /// only, when the call does not name the workspace folder, when the working folder cannot be
    /// placed in it, or when its run's name is another script's.
    pub(super) fn placed(&mut self, script: &Script, scripts: &Scripts, meta: Option<&Value>) -> Result<Option<Placed>, RpcError> {
        let Some(meta) = meta.filter(|_| script.worktree) else { return Ok(None) };
        let name = &script.name;
        let workspace = meta[WORKSPACE_FOLDER_META].as_str().ok_or_else(|| {
            refused(
                "worktree",
                format!(
                    "{name} runs in the agent's own folder, but this call did not name the workspace folder ({WORKSPACE_FOLDER_META}), so the Runner cannot tell where that folder is in the workspace: this Papote is older than the Runner plugin. Nothing was started: ask the person to update Papote."
                ),
            )
        })?;
        let Some(working) = meta[WORKING_FOLDER_META].as_str() else { return Ok(None) };
        let rel = match place(workspace, working) {
            Ok(Place::Workspace) => return Ok(None),
            Ok(Place::Inside(rel)) => rel,
            Err(why) => return Err(refused("worktree", format!("{name} runs in the agent's own folder, which the Runner cannot place: {why}."))),
        };
        let cwd = run_cwd(&rel, script.cwd.as_deref()).map_err(|why| refused("worktree", format!("{name} cannot run in {rel}: {why}")))?;
        let run = run_name(name, &rel);
        if scripts.index_of(&run).is_some() {
            return Err(refused(
                "worktree",
                format!("{name} cannot run in {rel}: its run there is named {run}, which is the name of another script of the file. Rename that script."),
            ));
        }
        self.worktrees
            .borrow_mut()
            .remember(&run, name, &rel, now_ms())
            .map_err(|why| refused("worktree", format!("{name} was not started in {rel}: {why}")))?;
        Ok(Some(Placed { name: run, cwd }))
    }
}

#[cfg(test)]
#[path = "plugin_worktree_tests.rs"]
mod tests;
