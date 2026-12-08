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
use crate::permission_items::{Act, Decision, Item, Kind, Permissions as ItemLists};
use crate::plugin::large::{LargePermission, classify_program};
use crate::plugin::permissions::{check_core_network, parse_program};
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
    /// What the person said **Never** to (wiki: Permissions and approval levels › 3, Papote's
    /// permissions): refused at once, with no card, whatever the lists above grant less
    /// precisely.
    #[serde(default)]
    #[ts(type = "string[]")]
    pub blocked: Vec<Item>,
}

impl CoreGrant {
    /// The Granted list as items: `program:<name>` and `network:<entry>`, in the order granted.
    pub fn granted_items(&self) -> Vec<Item> {
        self.programs
            .iter()
            .map(|p| format!("program:{p}"))
            .chain(self.network.iter().map(|n| format!("network:{n}")))
            .filter_map(|text| Item::parse(&text).ok())
            .collect()
    }

    /// What the core's lists say about `act`: Granted, Blocked (the most precise item wins, a
    /// tie goes to Blocked), or not listed.
    pub fn decide(&self, act: &Act) -> Decision {
        ItemLists {
            granted: self.granted_items(),
            blocked: self.blocked.clone(),
        }
        .decide(act)
    }

    /// Adds `item` to Blocked; `false` when it was there already.
    pub fn block_item(&mut self, item: Item) -> bool {
        if self.blocked.contains(&item) {
            return false;
        }
        self.blocked.push(item);
        true
    }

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
        check_core_network(entry)?;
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
        for text in &change.unblock {
            let item = Item::parse(text).map_err(|e| e.to_string())?;
            next.blocked.retain(|b| *b != item);
        }
        for text in &change.block {
            let item = Item::parse(text).map_err(|e| e.to_string())?;
            // What is blocked is no longer granted: the same item leaves its list.
            match item.kind() {
                Kind::Program if !item.is_glob() => {
                    next.programs.retain(|p| p != item.target());
                    next.program_paths.remove(item.target());
                }
                Kind::Network if !item.is_glob() => next.network.retain(|e| e != item.target()),
                _ => {}
            }
            next.block_item(item);
        }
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
            blocked: self.blocked.iter().map(Item::to_string).collect(),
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
    /// Items to take out of Blocked (`program:docker`).
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub unblock: Vec<String>,
    /// Items to add to Blocked (**Block**): a named program or host leaves the granted lists.
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub block: Vec<String>,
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
    /// What was blocked (**Never**), as items: `program:docker`.
    #[serde(default)]
    pub blocked: Vec<String>,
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
    fn every_port_is_granted_for_loopback_only() {
        let mut g = CoreGrant::default();
        for ok in [
            "https://127.0.0.1:*",
            "http://localhost:*",
            "tcp://localhost:*",
        ] {
            assert_eq!(g.add_host(ok), Ok(true), "{ok}");
        }
        for bad in [
            "https://example.org:*",
            "https://10.0.0.1:*",
            "https://*:*",
            "https://127.0.0.1:*0",
        ] {
            assert!(g.add_host(bad).is_err(), "{bad}");
        }
        let act = |t: &str| Act::parse(t).unwrap();
        assert_eq!(
            g.decide(&act("network:https://127.0.0.1:61997")),
            Decision::Granted
        );
        assert_eq!(
            g.decide(&act("network:https://127.0.0.2:61997")),
            Decision::NotListed
        );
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
            unblock: Vec::new(),
            block: Vec::new(),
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
    fn the_cores_lists_answer_as_items_and_a_block_can_be_lifted() {
        let mut g = CoreGrant::default();
        g.add_program("cargo", None).unwrap();
        g.add_host("https://crates.io").unwrap();
        let act = |t: &str| Act::parse(t).unwrap();
        assert_eq!(g.decide(&act("program:cargo")), Decision::Granted);
        assert_eq!(
            g.decide(&act("network:https://crates.io")),
            Decision::Granted
        );
        assert_eq!(g.decide(&act("program:docker")), Decision::NotListed);
        assert!(g.block_item(Item::parse("program:*").unwrap()));
        assert!(!g.block_item(Item::parse("program:*").unwrap()));
        assert_eq!(
            g.decide(&act("program:cargo")),
            Decision::Granted,
            "a value beats a glob"
        );
        assert_eq!(g.decide(&act("program:docker")), Decision::Blocked);
        assert_eq!(g.view().blocked, ["program:*"]);
        let lift = CoreGrantChange {
            unblock: vec!["program:*".into()],
            ..Default::default()
        };
        let next = g.apply(&lift, &BTreeMap::new()).unwrap();
        assert_eq!(next.decide(&act("program:docker")), Decision::NotListed);
        let bad = CoreGrantChange {
            unblock: vec!["bogus".into()],
            ..Default::default()
        };
        assert!(g.apply(&bad, &BTreeMap::new()).is_err());
    }

    #[test]
    fn blocking_a_named_program_or_host_takes_it_out_of_the_granted_lists() {
        let mut g = CoreGrant::default();
        g.add_program("docker", Some("/bin/docker".into())).unwrap();
        g.add_host("https://a.org").unwrap();
        let change = CoreGrantChange {
            block: vec!["program:docker".into(), "network:https://a.org".into()],
            ..Default::default()
        };
        let next = g.apply(&change, &BTreeMap::new()).unwrap();
        assert!(next.programs.is_empty() && next.network.is_empty());
        assert!(!next.program_paths.contains_key("docker"));
        let act = |t: &str| Act::parse(t).unwrap();
        assert_eq!(next.decide(&act("program:docker")), Decision::Blocked);
        assert_eq!(
            next.decide(&act("network:https://a.org")),
            Decision::Blocked
        );
        let bad = CoreGrantChange {
            block: vec!["nonsense".into()],
            ..Default::default()
        };
        assert!(g.apply(&bad, &BTreeMap::new()).is_err());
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
