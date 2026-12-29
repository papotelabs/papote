//! The rules of an install (wiki: Updates and distribution › Install flow; Installing from a
//! folder or a zip): what installing a package would do, checked before anything moves
//! ([`plan_install`]), and why an install, an **Undo** or a removal from disk is refused
//! ([`InstallRefusal`]).
//!
//! Pure: `papote-plugin-host` reads the package's manifest and the installed record, computes
//! the checksum and moves the files. A plan is what the person confirms; applying it is refused
//! with [`InstallRefusal::Changed`] unless the package, read again, gives the same plan, so one
//! confirmation never installs or grants more than was shown (as `plugin.add` does).

use super::added::{Found, declared_conflicts};
use super::install::InstalledPlugin;
use super::manifest::Manifest;
use super::names::PluginId;
use super::permissions::Permissions;
use super::refusal::{PluginRef, RequirementFault};
use super::reload::{is_empty, ungranted};
use super::semver::{Version, satisfies};
use crate::ids::WorkspaceSlug;
use crate::permission_items::request::Request;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::BTreeSet;
use ts_rs::TS;

pub use super::install_powers::PowerChanges;

/// What the plan is checked against: the plugins found now and the Papote that runs.
#[derive(Debug, Clone, Copy)]
pub struct InstallScope<'a> {
    /// Every plugin the catalogue holds now, local and installed: `requires` and `conflicts`
    /// are checked against it, and its plugins that require the one installed are its
    /// dependents.
    pub found: &'a Found,
    /// The ids read from local folders: an installed plugin of one of them is shadowed.
    pub local: &'a BTreeSet<String>,
    /// This Papote's version.
    pub papote_version: &'a str,
    /// The `papote` compatibility range the package's source gives for this version (a
    /// catalogue record's `papote`); `None` when it has none, as a file has none. The two
    /// should agree, but the manifest's own `papote`, when it has one, is the range checked:
    /// it is what the load checks again.
    pub papote_range: Option<&'a str>,
}

/// What an install would be, relative to the installed version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum InstallKind {
    /// Not installed yet.
    New,
    /// A newer version than the installed one.
    Update,
    /// The version installed, again (**Reinstall**).
    Reinstall,
    /// An older version than the installed one (**Downgrade**, confirmed).
    Downgrade,
}

/// What the new version asks for beside the version it replaces. For a new install, `added`
/// and `addedItems` are everything it asks for.
///
/// `added` and `removed` are the block the cards draw, which cannot say every glob
/// ([`Manifest::permissions`]); `addedItems` and `removedItems` are the requested items
/// themselves, so a glob an update adds (any network host, or every `.pem` file under the home
/// folder) is never missed: either list holding anything is an added permission, which always
/// asks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PermissionDiff {
    /// What it asks for that the version it replaces did not.
    pub added: Permissions,
    /// What the version it replaces asked for that it no longer does.
    pub removed: Permissions,
    /// The items (`network:https://*.docker.io`) it requests that the version it replaces did
    /// not, as written, sorted.
    pub added_items: Vec<String>,
    /// The items the version it replaces requested that it no longer does, sorted.
    pub removed_items: Vec<String>,
}

impl PermissionDiff {
    /// The diff of `candidate` against `before` (`None`: it replaces nothing readable, so
    /// everything counts as added).
    fn between(candidate: &Manifest, before: Option<&Manifest>) -> Self {
        let block: Permissions = before.map(|m| m.permissions.clone()).unwrap_or_default();
        let old: &[Request] = before.map_or(&[], |m| &m.requests);
        Self {
            added: ungranted(&candidate.permissions, &block),
            removed: ungranted(&block, &candidate.permissions),
            added_items: items_beyond(&candidate.requests, old),
            removed_items: items_beyond(old, &candidate.requests),
        }
    }

    /// Whether the new version asks for anything the replaced one did not.
    pub fn adds_any(&self) -> bool {
        !is_empty(&self.added) || !self.added_items.is_empty()
    }
}

/// The items of `these` that `others` does not request, as text, sorted and each once.
fn items_beyond(these: &[Request], others: &[Request]) -> Vec<String> {
    let others: BTreeSet<String> = others.iter().map(|r| r.item.to_string()).collect();
    let these: BTreeSet<String> = these.iter().map(|r| r.item.to_string()).collect();
    these.difference(&others).cloned().collect()
}

/// Why a package cannot be installed now. Every one blocks the install.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum InstallProblem {
    /// The `papote` range (the manifest's, else the source's) leaves out this Papote.
    #[error("it needs Papote {range}, and this is {papote}")]
    Incompatible {
        /// This Papote's version.
        papote: String,
        /// The range, as written.
        range: String,
    },
    /// The source's `papote` range cannot be read.
    #[error("its Papote range {range:?} is not understood")]
    UnreadablePapoteRange {
        /// The range, as written.
        range: String,
    },
    /// A plugin its `requires` names is missing or out of range.
    #[error("it requires {requires} {range}, but {cause}")]
    Requirement {
        /// The plugin required.
        requires: PluginRef,
        /// The range, as written.
        range: String,
        /// Why it is not met.
        cause: RequirementFault,
    },
    /// A plugin found requires this one at a range the new version leaves.
    #[error("{plugin} requires it at {range}")]
    BreaksDependent {
        /// The plugin whose `requires` names this one.
        plugin: PluginRef,
        /// Its range, as written.
        range: String,
    },
    /// A plugin read in place from a saved local folder has its id: Papote runs that copy,
    /// whose grants were given to it, and an installed copy never takes them over.
    #[error(
        "{plugin} is read from the local folder {folder}, which keeps its id: remove that \
         folder from Plugins › Sources (or change the id in its plugin.json), then install again"
    )]
    LocalCopy {
        /// The plugin of the folder.
        plugin: PluginRef,
        /// The plugin's folder, as the catalogue read it.
        folder: String,
    },
}

/// What installing a package would do: the answer of a plan, confirmed by the person, then
/// handed back to apply it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct InstallPlan {
    /// The plugin's id, from its `plugin.json`.
    pub plugin: PluginId,
    /// Its display name.
    pub name: String,
    /// The version the package holds.
    pub version: String,
    /// New, update, reinstall or downgrade.
    pub kind: InstallKind,
    /// The active version it replaces; `null` for a new install.
    pub replaces: Option<String>,
    /// SHA-256 of the package (or its tree), lowercase hex: what is recorded.
    pub checksum: String,
    /// Permissions asked beside the version replaced.
    pub permissions: PermissionDiff,
    /// What it can do beyond its permissions that the version replaced could not.
    pub powers: PowerChanges,
    /// The plugins found that it declares `conflicts` with, or that declare it: installing is
    /// allowed, adding both to one workspace is not.
    pub conflicts: Vec<PluginRef>,
    /// A local folder's plugin of the same id will keep hiding it.
    pub shadowed_by_local: bool,
    /// Why it cannot be installed; empty when it can.
    pub problems: Vec<InstallProblem>,
}

impl InstallPlan {
    /// Whether nothing blocks it.
    pub fn can_apply(&self) -> bool {
        self.problems.is_empty()
    }
}

/// The plan of installing `candidate`, whose checksum is `checksum`, over `installed` (the
/// record of the same id, if any), whose active version's manifest is `replaced` (`None` when
/// it cannot be read, then everything counts as added).
pub fn plan_install(
    candidate: &Manifest,
    checksum: String,
    installed: Option<&InstalledPlugin>,
    replaced: Option<&Manifest>,
    scope: &InstallScope<'_>,
) -> InstallPlan {
    let id = candidate.id.as_str();
    let replaces = installed.map(|p| p.active.clone());
    let kind = match &replaces {
        None => InstallKind::New,
        Some(active) => match compare(&candidate.version, active) {
            Ordering::Greater => InstallKind::Update,
            Ordering::Equal => InstallKind::Reinstall,
            Ordering::Less => InstallKind::Downgrade,
        },
    };
    let permissions = PermissionDiff::between(candidate, replaced);
    let powers = PowerChanges::between(candidate, replaced);
    let mut problems = papote_problems(candidate.papote.as_deref(), scope);
    problems.extend(requirement_problems(candidate, scope.found));
    problems.extend(dependent_problems(id, &candidate.version, scope.found));
    InstallPlan {
        plugin: candidate.id.clone(),
        name: candidate.name.clone(),
        version: candidate.version.clone(),
        kind,
        replaces,
        checksum,
        permissions,
        powers,
        conflicts: conflicts(candidate, scope.found),
        shadowed_by_local: scope.local.contains(id),
        problems,
    }
}

/// Orders two versions as semver; one that does not read sorts as text, after the others.
fn compare(a: &str, b: &str) -> Ordering {
    match (Version::parse(a), Version::parse(b)) {
        (Some(a), Some(b)) => a.cmp(&b),
        _ => a.cmp(b),
    }
}

/// Whether this Papote is in the manifest's range (`own`), else in the source's.
fn papote_problems(own: Option<&str>, scope: &InstallScope<'_>) -> Vec<InstallProblem> {
    let Some(range) = own.or(scope.papote_range) else {
        return Vec::new();
    };
    match satisfies(range, scope.papote_version) {
        Some(true) => Vec::new(),
        Some(false) => vec![InstallProblem::Incompatible {
            papote: scope.papote_version.to_owned(),
            range: range.to_owned(),
        }],
        None => vec![InstallProblem::UnreadablePapoteRange {
            range: range.to_owned(),
        }],
    }
}

/// Each `requires` of `m` not met by the plugins found (itself left out: a plugin cannot meet
/// its own requirement).
fn requirement_problems(m: &Manifest, found: &Found) -> Vec<InstallProblem> {
    let mut out = Vec::new();
    for (dep, range) in &m.requires {
        let cause = match found.get(dep).filter(|d| d.id != m.id) {
            None => RequirementFault::Missing,
            Some(d) => match satisfies(range, &d.version) {
                Some(true) => continue,
                Some(false) => RequirementFault::WrongVersion {
                    found: d.version.clone(),
                    wanted: range.clone(),
                },
                None => RequirementFault::UnreadableRange,
            },
        };
        out.push(InstallProblem::Requirement {
            requires: PluginRef::of(found, dep),
            range: range.clone(),
            cause,
        });
    }
    out
}

/// The plugins found (other than `id`) that require `id` at a range `version` leaves. Used by
/// a plan and by **Undo** (the version gone back to must still suit them).
///
/// A range that cannot be read is not held against `version`: it is the dependent's fault, its
/// own manifest already warns of it, and holding it would refuse every install of `id`,
/// security fixes included, until the dependent is fixed.
pub fn dependent_problems(id: &str, version: &str, found: &Found) -> Vec<InstallProblem> {
    found
        .valid
        .iter()
        .filter(|m| m.id.as_str() != id)
        .filter_map(|m| {
            let range = m.requires.get(id)?;
            (satisfies(range, version) == Some(false)).then(|| InstallProblem::BreaksDependent {
                plugin: PluginRef::of(found, m.id.as_str()),
                range: range.clone(),
            })
        })
        .collect()
}

/// The plugins found that `m` declares `conflicts` with, or that declare `m`, each once.
fn conflicts(m: &Manifest, found: &Found) -> Vec<PluginRef> {
    let id = m.id.as_str();
    let mut ids: BTreeSet<String> = declared_conflicts(m)
        .into_iter()
        .filter(|c| c != id && found.get(c).is_some())
        .collect();
    ids.extend(
        (found.valid.iter())
            .filter(|o| o.id.as_str() != id && declared_conflicts(o).contains(id))
            .map(|o| o.id.to_string()),
    );
    ids.iter().map(|c| PluginRef::of(found, c)).collect()
}

/// Why an install, an **Undo** or a removal from disk was refused. Also the `data` the shell
/// reads (`reason` names the case).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(
    tag = "reason",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum InstallRefusal {
    /// The plan has problems: nothing was installed.
    #[error("{plugin} cannot be installed: {}", list(problems))]
    Problems {
        /// The plugin.
        plugin: String,
        /// Every problem.
        problems: Vec<InstallProblem>,
    },
    /// The package, read again, no longer gives the plan the person confirmed: plan again.
    #[error("what installing {plugin} would do changed since it was shown; ask again")]
    Changed {
        /// The plugin.
        plugin: String,
    },
    /// The plugin is not installed.
    #[error("{plugin} is not installed")]
    NotInstalled {
        /// The plugin.
        plugin: String,
    },
    /// **Undo** has no version to go back to.
    #[error("{plugin} has no previous version to go back to")]
    NoPrevious {
        /// The plugin.
        plugin: String,
    },
    /// Going back would break plugins that require the version installed now.
    #[error("going back to {plugin} {version} would break: {}", list(problems))]
    UndoBreaks {
        /// The plugin.
        plugin: String,
        /// The version **Undo** would go back to.
        version: String,
        /// The dependents it would break.
        problems: Vec<InstallProblem>,
    },
    /// Workspaces have it added: remove it from them first.
    #[error("{plugin} is added to {}: remove it there first", workspaces.iter().map(WorkspaceSlug::as_str).collect::<Vec<_>>().join(", "))]
    InUse {
        /// The plugin.
        plugin: String,
        /// The workspaces it is added to.
        workspaces: Vec<WorkspaceSlug>,
    },
}

fn list(problems: &[InstallProblem]) -> String {
    let all: Vec<String> = problems.iter().map(ToString::to_string).collect();
    all.join("; ")
}

/// Removing `plugin` from disk is refused while `added_in` (the workspaces it is added to) is
/// not empty.
pub fn check_uninstall(plugin: &str, added_in: Vec<WorkspaceSlug>) -> Result<(), InstallRefusal> {
    if added_in.is_empty() {
        Ok(())
    } else {
        Err(InstallRefusal::InUse {
            plugin: plugin.to_owned(),
            workspaces: added_in,
        })
    }
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;
