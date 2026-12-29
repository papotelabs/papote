//! What an **Add** would add ([`AddPlan`]), each plugin with what it asks for. A child of
//! [`super`], which re-exports it.

use crate::permission_items::RiskSizes;
use crate::plugin::grant_place::GrantPlace;
use crate::plugin::host::{HostFlag, host_flags};
use crate::plugin::large::{ProgramFlag, program_flags};
use crate::plugin::manifest::{BackendKind, Manifest};
use crate::plugin::permissions::Permissions;
use crate::plugin::power_ui::UiClaims;
use crate::plugin::program_check::ProgramCheck;
use crate::plugin::request_view::{RequestView, ToolView, requests_of, sized_all, tools_of};
use crate::plugin::unusable::{HostPlace, UnusableRoot};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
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
    /// `%APPDATA%`), or a `${workspace}` root in a workspace with no folder (`noFolder`), or a
    /// `${home}` root on a machine with no home folder (`noHome`). Only a `wasm` backend is
    /// judged (it is the one started in the sandbox); empty for a native or backend-less
    /// plugin. Computed by the core ([`HostPlace::unusable_for`]), never read from the
    /// manifest; [`AddPlan::same_grants`] ignores it, being derived from `permissions`.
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
    /// The items it requests, in words, each with its size and whether it is optional: the
    /// add card's checkboxes, and what adding grants. Computed by the core;
    /// [`AddPlan::same_grants`] compares only the set of their `item`s (a glob the
    /// `permissions` block cannot say is only here), not their words, sizes or order.
    /// Always sent; optional in TypeScript only so views built before it still type.
    #[serde(default)]
    #[ts(as = "Option<Vec<RequestView>>", optional)]
    pub requests: Vec<RequestView>,
    /// Its tools with the size each declares, which the add card lists. Computed by the core;
    /// [`AddPlan::same_grants`] ignores it. Always sent; optional in TypeScript as `requests`.
    #[serde(default)]
    #[ts(as = "Option<Vec<ToolView>>", optional)]
    pub tools: Vec<ToolView>,
    /// The requested items the person left unticked on the card: not granted when it is added
    /// (an item stays not listed, so a tool call that needs it is judged by the approval
    /// level). Empty when everything is ticked. [`AddPlan::same_grants`] ignores it: it is the
    /// person's choice among what the plan shows, not something the manifest asks for.
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub declined: Vec<String>,
    /// A power plugin (`"power": true`): it runs as the person when native, and may change
    /// Papote's own interface. Adding it records `power` in its grant, so
    /// [`AddPlan::same_grants`] compares it. False in a plan or card written before it existed.
    #[serde(default)]
    pub power: bool,
    /// What it claims of Papote's interface ([`Manifest::ui_claims`]); absent when nothing.
    /// Computed by the core from the manifest; [`AddPlan::same_grants`] ignores it, as the
    /// grant records only `power`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ui: Option<UiClaims>,
    /// The SHA-256 of its wasm component as `plugin.addPlan` read it: what the person
    /// confirms with the rest of the plan. The add is refused when the artifact's digest is
    /// another then ([`PluginGateway::add`](crate::plugin::gateway::PluginGateway::add)).
    /// `None` for a native or backend-less plugin, and in a plan that was not pinned (a card's):
    /// that add records the digest it reads. [`AddPlan::same_grants`] ignores it: the gateway
    /// compares it apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub component_sha256: Option<String>,
    /// Where the copy `plugin.addPlan` read lives ([`GrantPlace`]): the copy the person
    /// confirms. The add is refused when the copy found then lives elsewhere, and records this
    /// place in the grant. `None` in a plan that was not pinned (a card's): that add records the
    /// place of the copy it finds. [`AddPlan::same_grants`] ignores it: the gateway compares it
    /// apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub place: Option<GrantPlace>,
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
            backend: m.backend_kind(),
            program_checks: Vec::new(),
            requests: requests_of(m, &RiskSizes::shipped()),
            tools: tools_of(m),
            declined: Vec::new(),
            power: m.power,
            ui: m.ui_claims(),
            component_sha256: None,
            place: None,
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

    /// Whether both plans add the same plugins in the same order with the same grants: the same
    /// set of requested items (`requests[].item`, every one of which adding grants) and every
    /// other field but the derived `unusable_here`, `program_flags`, `host_flags`, `backend`,
    /// `program_checks`, `tools` and `ui`, which a shell may not send back, and `declined`, the
    /// person's choice among what the plan shows.
    pub fn same_grants(&self, other: &AddPlan) -> bool {
        let bare = |p: &AddPlan| {
            let mut p = p.clone();
            let items: Vec<BTreeSet<String>> = p
                .plugins
                .iter_mut()
                .map(|planned| {
                    planned.unusable_here.clear();
                    planned.program_flags.clear();
                    planned.host_flags.clear();
                    planned.backend = None;
                    planned.program_checks.clear();
                    planned.tools.clear();
                    planned.declined.clear();
                    planned.ui = None;
                    planned.component_sha256 = None;
                    planned.place = None;
                    // An account's scopes are part of what it asks.
                    std::mem::take(&mut planned.requests)
                        .into_iter()
                        .map(|r| {
                            if r.scopes.is_empty() {
                                r.item
                            } else {
                                format!("{} {}", r.item, r.scopes.join(" "))
                            }
                        })
                        .collect()
                })
                .collect();
            (p, items)
        };
        bare(self) == bare(other)
    }

    /// This plan with every request sized by `sizes`, the person's Risk sizes table.
    pub fn with_sizes(mut self, sizes: &RiskSizes) -> Self {
        for planned in &mut self.plugins {
            planned.requests = sized_all(std::mem::take(&mut planned.requests), sizes);
        }
        self
    }

    /// This plan with the items of `declined` (by plugin id) left unticked, in place of what it
    /// had for those plugins; a plugin the map does not name keeps its own.
    pub fn declining(mut self, declined: &std::collections::BTreeMap<String, Vec<String>>) -> Self {
        for planned in &mut self.plugins {
            if let Some(items) = declined.get(&planned.id) {
                planned.declined = items.clone();
            }
        }
        self
    }
}
