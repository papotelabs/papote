//! Plugins added to a workspace (wiki: Plugin system design, Lifecycle: *Enable per workspace*;
//! Permissions and isolation). A plugin found in the plugin folders does nothing in a workspace
//! until it is added there; then it runs, offers its tools and draws its contributions.
//!
//! Adding grants everything the manifest's `permissions` block asks for, and adds the plugins
//! its `requires` names that are not there yet (one **Add** grants them all). It is refused when
//! a requirement cannot be met or a declared `conflicts` is between the plugins concerned.
//! Removing is refused while another added plugin requires the one removed.
//!
//! The rules are pure: the gateway reads the records ([`PluginGrant`]) from the store and the
//! plugins found ([`Found`]) from the host, and writes the result back to both.

pub use super::refusal::{
    ChangeRefusal, ChangeRefusalData, PluginRef, RequirementFault, UnmetRequirement,
};

#[path = "added_plan.rs"]
mod plan;
pub use plan::{AddPlan, PlannedPlugin};

use super::PluginError;
use super::grant_items::GrantItems;
use super::manifest::{BackendKind, Manifest};
use super::names::PluginId;
use super::permissions::{Permissions, ProgramRequirement};
use super::program_check::ProgramCheck;
use super::semver::satisfies;
use crate::not_found::NotFoundReason;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use ts_rs::TS;

/// A plugin added to one workspace: what the person granted when they added it. Kept in the
/// store (SQLite, the person's own), never in the workspace folder, so a cloned repository
/// cannot add a plugin or grant it anything (wiki: Threat model).
///
/// Every field is required: the grants written before this shape were removed by store
/// migration 8 (decided 2026-11-15, no backward compatibility for added plugins).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginGrant {
    /// The plugin's id.
    pub plugin: PluginId,
    /// Its version when it was added, or when Papote last recorded its files
    /// (`component_sha256`).
    pub version: String,
    /// The manifest's `permissions` block as it was when added: all of it is granted. A wasm
    /// plugin's runner is started from it (its file roots are enforced; the rest is not yet);
    /// a native plugin's is not enforced.
    pub permissions: Permissions,
    /// The plugin's permissions as items: the Granted and Blocked lists (wiki: Permissions and
    /// approval levels › 3), the truth `permissions` is a view of ([`super::grant_items`]).
    /// Both empty in a grant recorded before them, which reads Granted from `permissions`.
    /// Always sent; optional in TypeScript only so views built before it still type.
    #[serde(default)]
    #[ts(as = "Option<GrantItems>", optional)]
    pub items: GrantItems,
    /// Where each granted program was found, by granted name (wiki: Plugin sandbox › Grants and
    /// recorded paths): resolved on the `PATH` when the plugin is added and again by **Detect
    /// again** (`PluginGateway::detect_programs`), and rechecked in the background at server
    /// start (`PluginGateway::recheck_programs_at_start`: not-usable ones are found again, a
    /// recorded path stays pinned and only has its version read again), never when a plugin
    /// starts, so a changed `PATH` changes nothing for a program still fine. A name not found has no entry (the runner
    /// answers `program-missing`).
    #[ts(type = "Record<string, string>")]
    pub program_paths: BTreeMap<String, PathBuf>,
    /// How each granted program stood when last detected (at add, and by **Detect again**):
    /// where it was found, the version its `--version` printed and whether that fits the
    /// manifest's requirement ([`super::program_check`]). `program_paths` holds the usable ones'
    /// paths. Empty in a grant recorded before the check existed (read as none: no migration).
    #[serde(default)]
    pub program_checks: Vec<ProgramCheck>,
    /// The backend kind it was added with (wiki: Plugin sandbox › The runner is started from the
    /// recorded grant). The host starts the plugin only as this kind: a manifest that says
    /// another kind now is refused at start until the plugin is added again, so an edited
    /// `plugin.json` cannot turn a sandboxed plugin into a native one. A plugin added without
    /// a backend is recorded as `wasm`, the default and sandboxed kind, with no component
    /// hash: it starts nothing, and a wasm backend it gains later does not start under this
    /// grant ([`PluginGrant::allows`]).
    pub backend: BackendKind,
    /// The digest of the backend files the person accepted, lowercase hex. A wasm plugin's is
    /// the SHA-256 of its component, set exactly when it was added with a wasm backend: adding
    /// one whose component cannot be read is refused, and a wasm start under a grant without it
    /// is refused ([`BackendChanged::NoComponent`]). A native plugin's is one digest over the
    /// files of the plugin its backend runs: its program when that is a file of the plugin, and
    /// each argument naming a file of the plugin. `None` for a plugin added without a backend,
    /// a native one that runs only a program found on the `PATH`, and a native grant recorded
    /// before native files were pinned (those pin nothing until the next update or Reload).
    ///
    /// Papote's own changes of the files record it again, with `version`: an installed update
    /// or Undo, a Reload, a local folder read again; and, once at load, a grant saved before
    /// updates were pinned (`pins_updates` false) whose version is not its plugin's (updated by
    /// an older Papote, which did not record it). At each start the files are hashed again: a
    /// plugin read from a local folder starts whatever they are (the change is logged); an
    /// installed one whose files changed any other way (a bumped version in `plugin.json`
    /// included), or whose manifest names no file to hash any more, does not start, and the
    /// error says to Reload or update it.
    pub component_sha256: Option<String>,
    /// Whether this grant was saved by a Papote that records `component_sha256` at each update,
    /// Reload and folder read: true on every grant written since (added, new permissions
    /// granted, files recorded, and the one acceptance at load). `false` (absent) only in a
    /// grant saved before: the load accepts its plugin's files once if its version moved
    /// ([`PluginGateway::load`](super::gateway::PluginGateway::load)), then sets it, so a
    /// version bumped in `plugin.json` never gets new files accepted without an update or a
    /// Reload. Always sent; optional in TypeScript only so fixtures built before it still type.
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub pins_updates: bool,
    /// When it was added.
    pub added_at: Timestamp,
    /// The bare names of its tools the person allowed with **Always allow** on a first-use gate
    /// card: a call of any other runs only once the person confirms it (wiki: Plugin abuse
    /// review, finding 3). Empty in a grant recorded before the gate existed (read as none: no
    /// migration), and when the plugin is added again.
    #[serde(default)]
    #[ts(type = "string[]")]
    pub allowed_tools: BTreeSet<String>,
    /// Whether the manifest said `"power": true` when it was added, so the person was shown a
    /// power plugin (wiki: Plugin sandbox › Power plugins, spec row 153). A `native` backend
    /// starts only under a grant that records it ([`BackendChanged::NotPower`]): an edited
    /// `plugin.json` cannot add it. `false` in a grant recorded before it existed (read as
    /// none: a native plugin added then must be added again).
    #[serde(default)]
    pub power: bool,
}

/// Why a grant does not allow its plugin to start as its manifest stands now.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BackendChanged {
    /// The manifest's kind is not the one recorded when the plugin was added.
    #[error(
        "its backend changed from {} to {} since it was added: remove it from this \
         workspace and add it again to grant the new kind",
        .recorded.as_str(), .now.as_str()
    )]
    Kind {
        /// The kind recorded in the grant.
        recorded: BackendKind,
        /// The kind the manifest says now.
        now: BackendKind,
    },
    /// The manifest has a wasm component now and the grant records none: the plugin was
    /// added without a backend.
    #[error(
        "it has a wasm component now and was added without one: remove it from this \
         workspace and add it again to grant it"
    )]
    NoComponent,
    /// A native backend, which runs as the person with no sandbox, and the grant does not
    /// record a power plugin.
    #[error(
        "a native backend runs without a sandbox and only a power plugin may have one, and it \
         was added without the power grant: remove it from this workspace and add it again to \
         grant it"
    )]
    NotPower,
}

impl PluginGrant {
    /// The grant of `m` as its manifest stands, added `at`, with its backend kind (`wasm` when
    /// it has none), and no program path or component hash recorded yet (the gateway resolves
    /// them, [`PluginGrant::program_names`]). An account request (`account:google`) names no
    /// account, so it is not granted here: the person picks one on its own card.
    pub fn of(m: &Manifest, at: Timestamp) -> Self {
        Self {
            plugin: m.id.clone(),
            version: m.version.clone(),
            items: GrantItems {
                granted: m
                    .requests
                    .iter()
                    .filter(|r| !r.item.is_account_request())
                    .map(|r| r.item.clone())
                    .collect(),
                ..Default::default()
            },
            permissions: m.permissions.clone(),
            program_paths: BTreeMap::new(),
            program_checks: Vec::new(),
            backend: m.backend.as_ref().map_or(BackendKind::Wasm, |b| b.kind()),
            component_sha256: None,
            pins_updates: true,
            added_at: at,
            allowed_tools: BTreeSet::new(),
            power: m.power,
        }
    }

    /// Whether this grant allows starting its plugin as `now`, the kind its manifest says
    /// today: only the kind recorded, as `wasm` only with a component hash recorded, and as
    /// `native` only with `power` recorded.
    pub fn allows(&self, now: BackendKind) -> Result<(), BackendChanged> {
        if self.backend != now {
            return Err(BackendChanged::Kind {
                recorded: self.backend,
                now,
            });
        }
        if now == BackendKind::Wasm && self.component_sha256.is_none() {
            return Err(BackendChanged::NoComponent);
        }
        if now == BackendKind::Native && !self.power {
            return Err(BackendChanged::NotPower);
        }
        Ok(())
    }

    /// The names whose paths are recorded: every `programs.always` entry, then every
    /// `programs.detect` entry, in order, each once. A `detect` program is granted only where
    /// its path is recorded: found on this machine when the plugin was added, or by **Detect
    /// again** after it was installed ([`super::sandbox`]; wiki: Plugin runtime › Programs).
    pub fn program_names(&self) -> Vec<String> {
        self.program_requirements()
            .into_iter()
            .map(|p| p.name)
            .collect()
    }

    /// [`PluginGrant::program_names`] with the version each asks for (`git>=2.40`): the first
    /// entry of a name wins.
    pub fn program_requirements(&self) -> Vec<ProgramRequirement> {
        program_requirements(&self.permissions)
    }
}

/// The programs whose paths a grant of `permissions` records, with the version each asks for:
/// every `programs.always` entry, then every `programs.detect` entry, in order, the first of a
/// name winning ([`PluginGrant::program_requirements`]).
pub fn program_requirements(permissions: &Permissions) -> Vec<ProgramRequirement> {
    let mut out: Vec<ProgramRequirement> = Vec::new();
    for p in permissions
        .programs_always()
        .into_iter()
        .chain(permissions.programs_detect())
    {
        if !out.iter().any(|o| o.name == p.name) {
            out.push(p);
        }
    }
    out
}

/// The plugins the host found, as the add and remove rules read them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    /// Valid manifests, one per id.
    pub valid: Vec<Manifest>,
    /// Refused manifests: their key (`folder:<name>`) and why.
    pub refused: BTreeMap<String, String>,
}

impl Found {
    /// The valid manifest of `id`.
    pub fn get(&self, id: &str) -> Option<&Manifest> {
        self.valid.iter().find(|m| m.id.as_str() == id)
    }
}

/// Why adding or removing gave no result.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChangeError {
    /// No such plugin ([`PluginError::NotFound`]), or its manifest was refused
    /// ([`PluginError::Unavailable`]).
    #[error(transparent)]
    Plugin(#[from] PluginError),
    /// A rule refused it.
    #[error(transparent)]
    Refused(#[from] ChangeRefusal),
}

fn is_added(added: &[PluginGrant], id: &str) -> bool {
    added.iter().any(|g| g.plugin.as_str() == id)
}

/// What adding `plugin` to a workspace whose added plugins are `added` would add: its missing
/// requirements first, then itself. Refused when it is unknown, refused, already added, a
/// requirement cannot be met, or a declared conflict lies between the plugins concerned.
pub fn plan_add<'a>(
    found: &'a Found,
    added: &[PluginGrant],
    plugin: &str,
) -> Result<Vec<&'a Manifest>, ChangeError> {
    let Some(target) = found.get(plugin) else {
        return Err(match found.refused.get(plugin) {
            Some(fault) => PluginError::Unavailable(fault.clone()),
            None => {
                PluginError::not_found(NotFoundReason::UnknownPlugin, format!("plugin {plugin}"))
            }
        }
        .into());
    };
    if is_added(added, plugin) {
        return Err(ChangeRefusal::AlreadyAdded(PluginRef::of(found, plugin)).into());
    }
    let mut plan = Vec::new();
    let mut visiting = Vec::new();
    visit(found, added, target, &mut plan, &mut visiting)?;
    check_conflicts(found, added, &plan)?;
    Ok(plan)
}

/// The plugins `papote.propose_plugin` could offer a workspace whose added plugins are
/// `added`: every valid plugin found that [`plan_add`] accepts (not added yet, its
/// requirements met, no conflict), sorted by id. The one list the instructions name and the
/// tool checks against, so the agent is never told of a plugin its proposal would refuse.
///
/// A plugin whose manifest says `experimental` is left out unless `experimental_plugins`
/// (Settings › Experimental), as the Marketplace hides it; one already added stays added, and
/// a requirement of a proposable plugin is not filtered (the person sees the whole plan).
pub fn proposable<'a>(
    found: &'a Found,
    added: &[PluginGrant],
    experimental_plugins: bool,
) -> Vec<&'a Manifest> {
    let mut out: Vec<&Manifest> = found
        .valid
        .iter()
        .filter(|m| experimental_plugins || !m.experimental)
        .filter(|m| plan_add(found, added, m.id.as_str()).is_ok())
        .collect();
    out.sort_by(|a, b| a.id.as_str().cmp(b.id.as_str()));
    out
}

/// Puts `m` in `plan` after the requirements it needs. A requirement already added or planned
/// is checked but not added again; a cycle ends where it began.
fn visit<'a>(
    found: &'a Found,
    added: &[PluginGrant],
    m: &'a Manifest,
    plan: &mut Vec<&'a Manifest>,
    visiting: &mut Vec<&'a str>,
) -> Result<(), ChangeRefusal> {
    if plan.iter().any(|p| p.id == m.id) || visiting.contains(&m.id.as_str()) {
        return Ok(());
    }
    visiting.push(m.id.as_str());
    for (dep, range) in &m.requires {
        let refuse = |fault| {
            ChangeRefusal::Requirement(Box::new(UnmetRequirement {
                plugin: PluginRef::of(found, m.id.as_str()),
                requires: PluginRef::of(found, dep),
                range: range.clone(),
                fault,
            }))
        };
        let Some(required) = found.get(dep) else {
            return Err(refuse(RequirementFault::Missing));
        };
        match satisfies(range, &required.version) {
            Some(true) => {}
            Some(false) => {
                return Err(refuse(RequirementFault::WrongVersion {
                    found: required.version.clone(),
                    wanted: range.clone(),
                }));
            }
            None => return Err(refuse(RequirementFault::UnreadableRange)),
        }
        if !is_added(added, dep) {
            visit(found, added, required, plan, visiting)?;
        }
    }
    visiting.pop();
    plan.push(m);
    Ok(())
}

/// The plugin ids `m`'s contributions declare `conflicts` with (wiki: Plugin manifest, 5.
/// Offering a slot); anything that is not a plugin id is left out, and so is `m`'s own id.
/// Read from contributions to plugins' slots only: a core slot's entry (`shell.link`…) is
/// typed and refuses fields it does not know, so it cannot carry `conflicts`.
pub fn declared_conflicts(m: &Manifest) -> BTreeSet<String> {
    m.contribute
        .other
        .values()
        .flatten()
        .flat_map(|entry| entry_plugin_ids(entry, "conflicts", &m.id))
        .collect()
}

/// The plugin ids of the list `key` of a contribution `entry` as written (`before`,
/// `after`, `conflicts`): anything that is not a plugin id is left out, and so is `own`,
/// the contributing plugin, which cannot order itself or conflict with itself.
pub fn entry_plugin_ids(entry: &Value, key: &str, own: &PluginId) -> Vec<String> {
    entry
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|id| PluginId::parse(id).is_ok() && *id != own.as_str())
        .map(str::to_owned)
        .collect()
}

/// Refuses the plan when a planned plugin declares a conflict with a plugin added or planned,
/// or an added plugin declares one with a planned plugin.
fn check_conflicts(
    found: &Found,
    added: &[PluginGrant],
    plan: &[&Manifest],
) -> Result<(), ChangeRefusal> {
    let planned = |id: &str| plan.iter().any(|p| p.id.as_str() == id);
    for m in plan {
        if let Some(with) = declared_conflicts(m)
            .into_iter()
            .find(|c| planned(c) || is_added(added, c))
        {
            return Err(ChangeRefusal::Conflict {
                plugin: PluginRef::of(found, m.id.as_str()),
                with: PluginRef::of(found, &with),
            });
        }
    }
    for grant in added {
        let Some(a) = found.get(grant.plugin.as_str()) else {
            continue;
        };
        if let Some(with) = declared_conflicts(a).into_iter().find(|c| planned(c)) {
            return Err(ChangeRefusal::Conflict {
                plugin: PluginRef::of(found, a.id.as_str()),
                with: PluginRef::of(found, &with),
            });
        }
    }
    Ok(())
}

/// The plugins added to the workspace (other than `plugin`) whose `requires` names `plugin`,
/// in the order added: while there is one, removing `plugin` is refused. An added plugin no
/// longer found requires nothing (its manifest cannot be read).
pub fn required_by(found: &Found, added: &[PluginGrant], plugin: &str) -> Vec<PluginRef> {
    added
        .iter()
        .filter(|g| g.plugin.as_str() != plugin)
        .filter(|g| {
            found
                .get(g.plugin.as_str())
                .is_some_and(|m| m.requires.contains_key(plugin))
        })
        .map(|g| PluginRef::of(found, g.plugin.as_str()))
        .collect()
}

/// Checks that `plugin` may be removed from a workspace whose added plugins are `added`: it
/// must be added, and no other added plugin may require it ([`required_by`]). A plugin no
/// longer found may always be removed.
pub fn check_remove(found: &Found, added: &[PluginGrant], plugin: &str) -> Result<(), ChangeError> {
    if !is_added(added, plugin) {
        let reason = if found.get(plugin).is_some() || found.refused.contains_key(plugin) {
            NotFoundReason::NotAdded
        } else {
            NotFoundReason::UnknownPlugin
        };
        return Err(PluginError::not_found(
            reason,
            format!("plugin {plugin} is not added to this workspace"),
        )
        .into());
    }
    let by = required_by(found, added, plugin);
    if by.is_empty() {
        Ok(())
    } else {
        Err(ChangeRefusal::RequiredBy {
            plugin: PluginRef::of(found, plugin),
            by,
        }
        .into())
    }
}
