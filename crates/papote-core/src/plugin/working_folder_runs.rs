//! The runs inside a conversation's working folder, stopped before the folder is ended
//! ([`super::PluginHost::stop_runs_under`]): on Windows a live process whose current folder
//! lies inside a worktree, or which holds its files open, makes the worktree's removal fail.
//! Runs belong to the core (the host's tables of runs, one per workspace and plugin), so the
//! core stops them, whichever plugin started them, before it asks the filler to end the folder.
//!
//! A run that does not end within [`FOLDER_RUNS_STOP_TIMEOUT`] does not block the end: the end
//! goes on, and its warnings name the run.

use super::names::PluginId;
use super::working_folder::cut;
use super::working_folder_end::{MAX_WARNING, MAX_WARNINGS};
use crate::ids::ScriptRunId;
use std::time::Duration;

/// How long the core waits for the runs inside a folder to end before it ends the folder
/// anyway. A stop kills at once on Windows; on Unix it gives `SIGTERM` 3 s before the kill.
pub const FOLDER_RUNS_STOP_TIMEOUT: Duration = Duration::from_secs(10);

/// A run of a script, in the table of `plugin`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderRun {
    /// The plugin whose table holds it (the Runner).
    pub plugin: PluginId,
    /// The script's name.
    pub script: String,
    /// The run.
    pub run: ScriptRunId,
}

/// What [`super::PluginHost::stop_runs_under`] did: the live runs found inside the folder,
/// each stopped or still live when the bound ran out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderRunsStopped {
    /// Ended within the bound; their records say the end of the folder stopped them.
    pub stopped: Vec<FolderRun>,
    /// Asked to stop but still live when the bound ran out: their stop goes on.
    pub still_live: Vec<FolderRun>,
}

impl FolderRunsStopped {
    /// The warning the end carries when a run is still live: one line naming each (script and
    /// run id), at most [`MAX_WARNING`] characters. `None` when every run ended.
    pub fn warning(&self) -> Option<String> {
        if self.still_live.is_empty() {
            return None;
        }
        let runs: Vec<String> = self
            .still_live
            .iter()
            .map(|r| format!("{} ({})", r.script, r.run))
            .collect();
        let text = format!(
            "Still running in the folder after the core asked it to stop: {}. Removing the \
             folder may fail while it runs; stop it from the Runner tab.",
            runs.join(", ")
        );
        Some(cut(&text, MAX_WARNING))
    }
}

/// `warning` first, then `others`, at most [`MAX_WARNINGS`] in all.
pub fn with_warning(warning: Option<String>, others: Vec<String>) -> Vec<String> {
    warning
        .into_iter()
        .chain(others)
        .take(MAX_WARNINGS)
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // a failing unwrap is a failing test
    use super::*;

    fn run(script: &str, id: &str) -> FolderRun {
        FolderRun {
            plugin: PluginId::parse("runner").unwrap(),
            script: script.into(),
            run: ScriptRunId::parse(id).unwrap(),
        }
    }

    #[test]
    fn only_a_run_still_live_warns_and_the_warning_names_it() {
        let mut done = FolderRunsStopped {
            stopped: vec![run("web", "x_01JD3X9A2K0000000000000000")],
            still_live: Vec::new(),
        };
        assert_eq!(done.warning(), None);
        done.still_live = vec![run("dev", "x_01JD3X9A2K0000000000000001")];
        let warning = done.warning().unwrap();
        assert!(
            warning.contains("dev (x_01JD3X9A2K0000000000000001)"),
            "{warning}"
        );
        let all = with_warning(Some(warning.clone()), vec!["a".into(); 5]);
        assert_eq!(all.len(), 5);
        assert_eq!(all[0], warning);
        assert_eq!(with_warning(None, vec!["a".into()]), ["a"]);
    }
}
