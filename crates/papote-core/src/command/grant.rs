//! The core's own workspace grant, owner `papote` (wiki: Core tools and cards › Which programs:
//! the grant): the programs `papote.run_trimmed` may start, where each was found, and the hosts
//! its commands may reach through the core proxy. One record per workspace, kept by the
//! person's store in a table of its own beside the plugins' grants, never in the workspace
//! folder (a cloned repository grants nothing).
//!
//! It is written by **Always allow** on a `permission-refused` card raised by the command tool,
//! and listed and changed on Settings › This workspace (`settings.coreGrant`,
//! `settings.changeCoreGrant`). Invariant: every entry passes the checks a plugin manifest's
//! entry passes (a bare program name, a network entry of the three schemes), each once.

use crate::ids::WorkspaceSlug;
use crate::plugin::large::{LargePermission, classify_program};
use crate::plugin::permissions::{check_network, parse_program};
use crate::store::StoreError;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use ts_rs::TS;

/// What the core's command tool may use in one workspace.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct CoreGrant {
    /// Granted program names (`cargo`), in the order granted. A name, never a path.
    #[serde(default)]
    pub programs: Vec<String>,
    /// Where each granted program was found when it was granted; a command runs it from
    /// there, whatever `PATH` says later. A name found nowhere has no entry.
    #[serde(default)]
    #[ts(type = "Record<string, string>")]
    pub program_paths: BTreeMap<String, PathBuf>,
    /// Hosts its commands may reach through the core proxy: `https://host[:port]`,
    /// `http://host[:port]`, `tcp://host:port`.
    #[serde(default)]
    pub network: Vec<String>,
}

impl CoreGrant {
    /// Whether `name` is granted.
    pub fn grants_program(&self, name: &str) -> bool {
        self.programs.iter().any(|p| p == name)
    }

    /// Adds a program with where it was found; `false` when it was granted already (the
    /// recorded path is then refreshed when one is given).
    pub fn add_program(&mut self, name: &str, path: Option<PathBuf>) -> Result<bool, String> {
        check_program_name(name)?;
        if let Some(path) = path {
            self.program_paths.insert(name.to_owned(), path);
        }
        if self.grants_program(name) {
            return Ok(false);
        }
        self.programs.push(name.to_owned());
        Ok(true)
    }

    /// Adds a network entry; `false` when it was there already.
    pub fn add_host(&mut self, entry: &str) -> Result<bool, String> {
        check_network(entry)?;
        if self.network.iter().any(|e| e == entry) {
            return Ok(false);
        }
        self.network.push(entry.to_owned());
        Ok(true)
    }

    /// Applies a change from Settings: removals first, then additions (with the paths found
    /// for added programs). Nothing changes when any entry is refused.
    pub fn apply(
        &self,
        change: &CoreGrantChange,
        found: &BTreeMap<String, PathBuf>,
    ) -> Result<CoreGrant, String> {
        let mut next = self.clone();
        next.programs
            .retain(|p| !change.remove_programs.contains(p));
        next.program_paths
            .retain(|p, _| !change.remove_programs.contains(p));
        next.network.retain(|e| !change.remove_network.contains(e));
        for name in &change.add_programs {
            next.add_program(name, found.get(name).cloned())?;
        }
        for entry in &change.add_network {
            next.add_host(entry)?;
        }
        Ok(next)
    }

    /// The view Settings › This workspace shows: each program with its path and class.
    pub fn view(&self) -> CoreGrantView {
        CoreGrantView {
            programs: self
                .programs
                .iter()
                .map(|name| GrantedCommand {
                    name: name.clone(),
                    path: self
                        .program_paths
                        .get(name)
                        .map(|p| p.to_string_lossy().into_owned()),
                    large: classify_program(name),
                })
                .collect(),
            network: self.network.clone(),
        }
    }
}

/// A program name as `argv[0]` must give it: a bare granted name (`cargo`), never a path or a
/// version constraint.
pub fn check_program_name(name: &str) -> Result<(), String> {
    let parsed = parse_program(name)?;
    if parsed.constraint.is_some() || parsed.name != name {
        return Err(format!("{name:?} is not a bare program name"));
    }
    Ok(())
}

/// A change of the core's grant from Settings › This workspace (`settings.changeCoreGrant`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct CoreGrantChange {
    /// Program names to grant; each is found on `PATH` now and its path recorded (a name found
    /// nowhere is granted without a path, and a command naming it says it is not found).
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub add_programs: Vec<String>,
    /// Program names to take back.
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub remove_programs: Vec<String>,
    /// Network entries to allow.
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub add_network: Vec<String>,
    /// Network entries to take back.
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub remove_network: Vec<String>,
}

/// One granted program as Settings › This workspace lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GrantedCommand {
    /// The granted name.
    pub name: String,
    /// Where it runs from; `null` when it was found nowhere when granted.
    pub path: Option<String>,
    /// Its large-permission class (a shell or an interpreter "can run any code"); `null` for
    /// an ordinary program. Every program also "can run commands as you".
    pub large: Option<LargePermission>,
}

/// The core's grant in one workspace, as `settings.coreGrant` returns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CoreGrantView {
    /// The granted programs, in the order granted.
    pub programs: Vec<GrantedCommand>,
    /// The hosts its commands may reach.
    pub network: Vec<String>,
}

/// Where the core's grants are kept: SQLite in `papote-store-sqlite` (its own table beside
/// `workspace_plugins`), in memory in the fakes.
#[async_trait]
pub trait CoreGrantStore: Send + Sync {
    /// The workspace's grant; empty when none was ever written.
    async fn core_grant(&self, workspace: &WorkspaceSlug) -> Result<CoreGrant, StoreError>;
    /// Replaces the workspace's grant.
    async fn set_core_grant(
        &self,
        workspace: &WorkspaceSlug,
        grant: &CoreGrant,
    ) -> Result<(), StoreError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_checked_and_kept_once() {
        let mut g = CoreGrant::default();
        assert_eq!(g.add_program("cargo", Some("/bin/cargo".into())), Ok(true));
        assert_eq!(g.add_program("cargo", None), Ok(false));
        assert_eq!(g.program_paths["cargo"], PathBuf::from("/bin/cargo"));
        for bad in ["../x", "/usr/bin/git", "git>=2", "a b", ""] {
            assert!(g.add_program(bad, None).is_err(), "{bad}");
        }
        assert_eq!(g.add_host("https://crates.io"), Ok(true));
        assert_eq!(g.add_host("https://crates.io"), Ok(false));
        assert!(g.add_host("ftp://x.org").is_err());
    }

    #[test]
    fn a_change_removes_then_adds_or_changes_nothing() {
        let mut g = CoreGrant::default();
        g.add_program("bash", Some("/bin/bash".into())).unwrap();
        g.add_host("https://a.org").unwrap();
        let found = BTreeMap::from([("cargo".to_owned(), PathBuf::from("/c/cargo"))]);
        let change = CoreGrantChange {
            add_programs: vec!["cargo".into()],
            remove_programs: vec!["bash".into()],
            add_network: vec!["tcp://db:5432".into()],
            remove_network: vec!["https://a.org".into()],
        };
        let next = g.apply(&change, &found).unwrap();
        assert_eq!(next.programs, ["cargo"]);
        assert!(!next.program_paths.contains_key("bash"));
        assert_eq!(next.network, ["tcp://db:5432"]);
        let view = next.view();
        assert_eq!(view.programs[0].path.as_deref(), Some("/c/cargo"));
        let bad = CoreGrantChange {
            add_network: vec!["nope".into()],
            ..Default::default()
        };
        assert!(g.apply(&bad, &found).is_err());
    }

    #[test]
    fn the_view_flags_shells() {
        let mut g = CoreGrant::default();
        g.add_program("pwsh", None).unwrap();
        let view = g.view();
        assert_eq!(view.programs[0].large, Some(LargePermission::AnyCode));
        assert_eq!(view.programs[0].path, None);
    }
}
