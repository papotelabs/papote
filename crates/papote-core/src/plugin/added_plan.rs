//! What an **Add** would add ([`AddPlan`]), each plugin with what it asks for. A child of
//! [`super`], which re-exports it.

use crate::plugin::host::{HostFlag, host_flags};
use crate::plugin::large::{ProgramFlag, backend_of, program_flags};
use crate::plugin::manifest::{BackendKind, Manifest};
use crate::plugin::permissions::Permissions;
use crate::plugin::program_check::ProgramCheck;
use crate::plugin::unusable::{HostPlace, UnusableRoot};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One plugin an **Add** would add, with what it asks for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlannedPlugin {
    /// Its id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Semver.
    pub version: String,
    /// Display text.
    pub description: String,
    /// Everything it would be granted.
    pub permissions: Permissions,
    /// The `permissions.files` roots, as written, the plugin would fail to start with here, each
    /// with why: a literal path that cannot be absolute on this OS (`os`: `/opt/tool` on
    /// Windows) or a root reaching Papote's app data folder (`appData`: a `${home}` around
    /// `%APPDATA%`), or a `${workspace}` root in a workspace with no folder (`noFolder`), or a `${home}` root on a machine with no home
    /// folder (`noHome`). Only
    /// a `wasm` backend is judged (it is the one
    /// started in the sandbox); empty for a native or backend-less plugin. Computed by the core
    /// ([`HostPlace::unusable_for`]), never read from the manifest;
    /// [`AddPlan::same_grants`] ignores it, being derived from `permissions`.
    #[serde(default)]
    pub unusable_here: Vec<UnusableRoot>,
    /// Every program it asks for (`programs.always`, then `programs.detect`), each once, with
    /// its large-permission class or `null` ([`crate::plugin::large`]). Computed by the core from the
    /// names, never read from the manifest, so a plugin cannot understate them. Every program
    /// also runs as the person: the shell says "Can run commands as you" for each one.
    /// [`AddPlan::same_grants`] ignores it, being derived from `permissions`; absent from a
    /// plan or card written before it existed (read as none).
    #[serde(default)]
    pub program_flags: Vec<ProgramFlag>,
    /// Every `permissions.host` value it asks for, in order, with whether it is large
    /// ([`crate::plugin::host`]): computed by the core, never read from the manifest. The card has one
    /// line per value ([`crate::plugin::host::HostCapability::label`]). [`AddPlan::same_grants`]
    /// ignores it, being derived from `permissions`; absent from a plan or card written
    /// before it existed (read as none).
    #[serde(default)]
    pub host_flags: Vec<HostFlag>,
    /// Its backend's kind, from the manifest: `wasm` runs in the Papote sandbox (the card says
    /// "Runs in the Papote sandbox. It can only reach what is listed."), `native` does not;
    /// `null` without a backend, or in a plan or card written before it existed.
    /// [`AddPlan::same_grants`] ignores it (the grant pins the kind at start).
    #[serde(default)]
    pub backend: Option<BackendKind>,
    /// Its `programs.always` as found on this machine now: path, version read from
    /// `--version` and whether it fits ([`crate::plugin::program_check`]), what the grant would record.
    /// Filled by `plugin.addPlan` (it runs the programs); empty in an `add-plugin` card and in
    /// a plan written before it existed. [`AddPlan::same_grants`] ignores it: it is detected
    /// again when the plugin is added.
    #[serde(default)]
    pub program_checks: Vec<ProgramCheck>,
}

impl PlannedPlugin {
    fn of(m: &Manifest, place: &HostPlace) -> Self {
        Self {
            id: m.id.to_string(),
            name: m.name.clone(),
            version: m.version.clone(),
            description: m.description.clone(),
            permissions: m.permissions.clone(),
            unusable_here: place.unusable_for(m.backend.as_ref(), &m.permissions),
            program_flags: program_flags(&m.permissions),
            host_flags: host_flags(&m.permissions.host),
            backend: backend_of(m),
            program_checks: Vec::new(),
        }
    }
}

/// What adding a plugin would add: the plugins its `requires` needs that are not added yet,
/// each before the plugins that need it, then the plugin asked for, last.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AddPlan {
    /// In the order they would be added.
    pub plugins: Vec<PlannedPlugin>,
}

impl AddPlan {
    /// The plan for these manifests, in order, judged for `place` (`unusableHere`).
    pub fn of(plan: &[&Manifest], place: &HostPlace) -> Self {
        Self {
            plugins: plan.iter().map(|m| PlannedPlugin::of(m, place)).collect(),
        }
    }

    /// Whether both plans add the same plugins in the same order with the same grants: every
    /// field but the derived `unusable_here`, `program_flags`, `host_flags`, `backend` and
    /// `program_checks`, which a shell may not send back.
    pub fn same_grants(&self, other: &AddPlan) -> bool {
        let bare = |p: &AddPlan| {
            let mut p = p.clone();
            for planned in &mut p.plugins {
                planned.unusable_here.clear();
                planned.program_flags.clear();
                planned.host_flags.clear();
                planned.backend = None;
                planned.program_checks.clear();
            }
            p
        };
        bare(self) == bare(other)
    }
}
