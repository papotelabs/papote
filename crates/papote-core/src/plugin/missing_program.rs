//! A recorded program that is gone (wiki: Plugin sandbox › A missing program): what the
//! component gets, and the notice that lets the person **Detect again**.
//!
//! **What the component gets.** `papote:plugin/process`'s `spawn` and `run` answer
//! `run-error::program-missing(text)`, a refusal the plugin reads like any other, never a trap.
//! `text` always starts with the granted name and ends with what to do:
//! - `<name> is no longer at <path>: detect the programs again`: a path is recorded and
//!   nothing is there now (uninstalled, moved);
//! - `<name> has no usable recorded path: detect the programs again`: it was not on the `PATH`,
//!   or not in the version the manifest asks ([`super::program_check::ProgramState`]), when its
//!   programs were last detected.
//!
//! The runner reports it as an `activity` of `interface: "process"`, `target` the name,
//! `outcome: "failed"` and `reason` [`PROGRAM_MISSING`] followed by `text`. From that report the
//! core raises one `notice` per workspace, plugin, program and reason for the server's life,
//! titled with the plugin's name and carrying a [`MissingProgram`], so the shell offers
//! **Detect again** (`plugin.detectPrograms`). Papote installs nothing: the person does, then
//! detects again.
//! A `detect` (optional) program not found raises none: the runner answers the plugin the same
//! way but reports no [`PROGRAM_MISSING`] reason, since the plugin may do without it.

use super::activity::{Activity, ActivityInterface, ActivityOutcome};
use super::names::PluginId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The prefix of the `reason` of a program-missing report, and of the text the core shows.
pub const PROGRAM_MISSING: &str = "program-missing: ";

/// A granted program a plugin could not run because it is not where its grant says: the
/// `programMissing` of a `notice`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MissingProgram {
    /// The plugin that tried: **Detect again** is `plugin.detectPrograms` for it in the
    /// notice's workspace.
    pub plugin: PluginId,
    /// The granted name (`git`).
    pub program: String,
    /// What the runner said, without [`PROGRAM_MISSING`] (`git is no longer at
    /// /usr/bin/git: detect the programs again`).
    pub reason: String,
}

impl MissingProgram {
    /// The missing program `activity` reports, if it is one: a runner's failed `process` use
    /// whose reason starts with [`PROGRAM_MISSING`]. The core's own command tool (`papote`) has
    /// no **Detect again** and is left out.
    pub fn of(activity: &Activity) -> Option<Self> {
        if activity.interface != ActivityInterface::Process
            || activity.outcome != ActivityOutcome::Failed
        {
            return None;
        }
        let reason = activity.reason.as_deref()?.strip_prefix(PROGRAM_MISSING)?;
        Some(Self {
            plugin: activity.plugin.plugin()?,
            program: activity.target.clone(),
            reason: reason.to_owned(),
        })
    }

    /// The notice's title, `name` being the plugin's as its manifest says it (its id when
    /// unknown): `Files could not run rg: it is missing`, with no final full stop.
    pub fn title(&self, name: &str) -> String {
        format!("{name} could not run {}: it is missing", self.program)
    }

    /// The notice's body: why, and what to do.
    pub fn body(&self) -> String {
        format!(
            "{}. Install it if it is not, then Detect again.",
            self.reason.trim_end_matches('.')
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::WorkspaceSlug;

    fn report(plugin: &str, outcome: ActivityOutcome, reason: Option<&str>) -> Activity {
        Activity::one(
            WorkspaceSlug::parse("main").unwrap(),
            super::super::names::GrantOwner::parse(plugin).unwrap(),
            ActivityInterface::Process,
            "git".into(),
            outcome,
            0,
            reason.map(str::to_owned),
        )
    }

    #[test]
    fn a_failed_run_with_the_prefix_is_a_missing_program() {
        let a = report(
            "files",
            ActivityOutcome::Failed,
            Some("program-missing: git is no longer at /usr/bin/git: detect the programs again"),
        );
        let m = MissingProgram::of(&a).unwrap();
        assert_eq!(m.plugin.as_str(), "files");
        assert_eq!(m.program, "git");
        assert_eq!(m.title("Files"), "Files could not run git: it is missing");
        assert_eq!(
            m.body(),
            "git is no longer at /usr/bin/git: detect the programs again. Install it if it is \
             not, then Detect again."
        );
        assert_eq!(
            serde_json::to_value(&m).unwrap(),
            serde_json::json!({
                "plugin": "files",
                "program": "git",
                "reason": "git is no longer at /usr/bin/git: detect the programs again",
            })
        );
    }

    #[test]
    fn other_reports_are_not() {
        for a in [
            report("files", ActivityOutcome::Failed, Some("exit 1")),
            report("files", ActivityOutcome::Allowed, Some("started")),
            report(
                "files",
                ActivityOutcome::Refused,
                Some("program-missing: x"),
            ),
            report("files", ActivityOutcome::Failed, None),
            report(
                "papote",
                ActivityOutcome::Failed,
                Some("program-missing: git"),
            ),
        ] {
            assert_eq!(MissingProgram::of(&a), None, "{a:?}");
        }
    }
}
