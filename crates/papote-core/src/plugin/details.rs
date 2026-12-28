//! What a plugin's store page shows (wiki: Plugin anatomy, Store page), built from its manifest
//! and the other plugins found: the answer of `plugin.details`.
//!
//! Everything here comes from `plugin.json`, or is computed from the plugins found (**required
//! by**, whether a required plugin is there and fits). What the catalogue owns (origin badge,
//! source, signature, rating, install counts) is not here: it does not exist yet, and a manifest
//! can never supply it.

use super::added::entry_plugin_ids;
use super::host::{HostFlag, host_flags};
use super::large::{ProgramFlag, program_flags};
use super::manifest::{BackendKind, Manifest};
use super::mark::PluginMark;
use super::permissions::Permissions;
use super::power_ui::UiClaims;
use super::program_check::ProgramCheck;
use super::request_view::{RequestView, ToolView, requests_of, tools_of};
use super::semver::satisfies;
use super::store_page::{Publisher, Screenshot};
use super::unusable::{HostPlace, UnusableRoot};
use crate::permission_items::RiskSizes;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// A plugin's store page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginDetails {
    /// The plugin's id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Semver of the plugin.
    pub version: String,
    /// The plugin contract version it was written for.
    pub api: u32,
    /// The one-line description; stands in for `about` when that is absent.
    pub description: String,
    /// Catalogue category.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub category: Option<String>,
    /// The logo's path, for `plugin.asset`; absent when none or dropped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub logo: Option<String>,
    /// The manifest's `icon`: a Lucide name the shell draws on the plugin's tile, or an `.svg`
    /// path; absent when it declares none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// The manifest's `mark`, the tangram tile the shell draws after `logo` and before `icon`;
    /// absent when it declares none or it was dropped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub mark: Option<PluginMark>,
    /// Who publishes it, as the manifest says (display only, not a trust mark).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub publisher: Option<Publisher>,
    /// SPDX license expression.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub license: Option<String>,
    /// Long description, Markdown. Rendered **without raw HTML**; an image is shown only when
    /// its target is in `aboutImages` (fetched with `plugin.asset`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub about: Option<String>,
    /// The image paths `about` shows, each servable by `plugin.asset`.
    pub about_images: Vec<String>,
    /// Screenshots, in order; each `path` servable by `plugin.asset`.
    pub screenshots: Vec<Screenshot>,
    /// Search keywords.
    pub keywords: Vec<String>,
    /// https URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub homepage: Option<String>,
    /// https URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub repository: Option<String>,
    /// https URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub support: Option<String>,
    /// What's new in this version, Markdown, rendered without raw HTML.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub release_notes: Option<String>,
    /// The plugins it cannot work without, by id.
    pub requires: Vec<Requirement>,
    /// The plugins found whose `requires` names this one, by id.
    pub required_by: Vec<Dependent>,
    /// Contributions that order themselves against other plugins or conflict with them.
    pub ordering: Vec<ContributionOrder>,
    /// What it may read, run and reach (the programs it needs are `permissions.programs`).
    pub permissions: Permissions,
    /// The `permissions.files` roots, as written, the plugin would fail to start with here, each
    /// with why: a literal path that cannot be absolute on this OS (`os`: `/opt/tool` on
    /// Windows) or a root reaching Papote's app data folder (`appData`: a `${home}` around
    /// `%APPDATA%`), or a `${home}` root on a machine with no home folder (`noHome`). Only a
    /// `wasm` backend is judged (it is the one
    /// started in the sandbox); empty for a native or backend-less plugin. Computed by the core
    /// ([`HostPlace::unusable_for`]), never read from the manifest. Never `noFolder`: the
    /// store page is instance-wide, with no workspace whose folder could be missing.
    pub unusable_here: Vec<UnusableRoot>,
    /// Every program it asks for, each once, with its large-permission class, as the add card
    /// has them ([`super::large::program_flags`]): computed from the names, never read from
    /// the manifest, so a plugin cannot understate them. The shell says "Can run commands as
    /// you" for each one.
    pub program_flags: Vec<ProgramFlag>,
    /// Every `permissions.host` value, with whether it is large, as the add card has them
    /// ([`super::host::host_flags`]): computed by the core, never read from the manifest.
    pub host_flags: Vec<HostFlag>,
    /// Its backend's kind: `wasm` runs in the Papote sandbox (the page's sandbox line);
    /// `null` without a backend.
    pub backend: Option<BackendKind>,
    /// How each of its `programs.always` stood when last detected in the workspace
    /// `plugin.details` was asked about (path, the version `--version` printed, found, missing,
    /// too old or too new: [`super::program_check`]), from its grant there. Empty when no
    /// workspace was given or it is not added there; the store page itself is instance-wide.
    #[serde(default)]
    pub program_checks: Vec<ProgramCheck>,
    /// The items it requests, in words, each with its size and whether it is optional
    /// ([`super::request_view`]); computed by the core.
    /// Always sent; optional in TypeScript only so views built before it still type.
    #[serde(default)]
    #[ts(as = "Option<Vec<RequestView>>", optional)]
    pub requests: Vec<RequestView>,
    /// Its tools with the size each declares. Always sent; optional in TypeScript as `requests`.
    #[serde(default)]
    #[ts(as = "Option<Vec<ToolView>>", optional)]
    pub tools: Vec<ToolView>,
    /// What it adds.
    pub adds: Adds,
    /// A power plugin (`"power": true`): it runs as the person when native, and may change
    /// Papote's own interface.
    #[serde(default)]
    pub power: bool,
    /// What it claims of Papote's interface ([`Manifest::ui_claims`]); absent when nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ui: Option<UiClaims>,
    /// Why parts of the manifest were dropped, one line each.
    pub warnings: Vec<String>,
}

/// One `requires` entry and how it stands among the plugins found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Requirement {
    /// The required plugin's id.
    pub plugin: String,
    /// The semver range, as written (`>=1.2.0 <2.0.0`).
    pub range: String,
    /// Whether a valid manifest of it is among the plugins found (instance-wide: it may be
    /// added to some workspaces and not others; the workspace's snapshot says which).
    /// `false`: it cannot be added, so neither can this plugin.
    pub installed: bool,
    /// Its name, when found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    /// Its version, when found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub version: Option<String>,
    /// Whether that version is in `range`; absent when not found or the range is not
    /// understood.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub satisfied: Option<bool>,
}

/// A plugin whose `requires` names this one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Dependent {
    /// Its id.
    pub plugin: String,
    /// Its name.
    pub name: String,
    /// The range it asks of this plugin.
    pub range: String,
}

/// `priority`, `before`, `after` and `conflicts` of one contribution (to a slot another plugin
/// offers). Listed only when it has one of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ContributionOrder {
    /// The slot id (`files.save.transform`).
    pub slot: String,
    /// The entry's name: its `id`, else `kind`, `scheme`, `handler` (never the title
    /// [`SlotAdds::names`] shows); absent when it has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub entry: Option<String>,
    /// Higher runs first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub priority: Option<i32>,
    /// Plugin ids it goes before.
    pub before: Vec<String>,
    /// Plugin ids it goes after.
    pub after: Vec<String>,
    /// Plugin ids it conflicts with.
    pub conflicts: Vec<String>,
}

/// What a plugin adds, counted from `contribute`, `tools`, `agents`, `settings`, `offer`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Adds {
    /// One per slot it contributes to, sorted by slot id.
    pub slots: Vec<SlotAdds>,
    /// Bare tool names the manifest lists (the real list comes from the running plugin).
    pub tools: Vec<String>,
    /// Bare agent names, from the agent files its `agents` patterns find.
    pub agents: Vec<String>,
    /// How many settings it has.
    pub settings: u32,
    /// Slots it offers to other plugins.
    pub offers: Vec<Offer>,
}

/// The entries of one slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlotAdds {
    /// The slot id (`shell.tab`, `conversation.card`, `files.save.transform`).
    pub slot: String,
    /// How many entries.
    pub count: u32,
    /// Each entry in the words a person reads, in manifest order: its title when the manifest
    /// gives one (a tab's, a command's, a status item's, a Dashboard panel's `title`; another
    /// plugin's slot may say `label`; a menu item without one, its command's), else its
    /// name: its `id`, else `kind`, `scheme`, `handler`. An entry with none of them is counted
    /// but not named. Display only: [`ContributionOrder::entry`] keeps the name.
    pub names: Vec<String>,
}

/// A slot the plugin offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Offer {
    /// Full id, `<plugin>.<name>`.
    pub id: String,
    /// `many`, `one`, `chain` or `menu`, as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<String>,
    /// `view` or `data`, as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub accepts: Option<String>,
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// An enum as `plugin.json` writes it (`many`, `data`).
fn as_written<T: Serialize>(v: &T) -> Option<String> {
    serde_json::to_value(v).ok()?.as_str().map(str::to_owned)
}

fn text_field(entry: &Value, key: &str) -> Option<String> {
    entry.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn entry_name(entry: &Value) -> Option<String> {
    ["id", "kind", "scheme", "handler"]
        .iter()
        .find_map(|k| text_field(entry, k))
}

/// An entry of another plugin's slot as a person reads it: its `title` (a Dashboard panel's),
/// else its `label`, else its [`entry_name`].
fn entry_title(entry: &Value) -> Option<String> {
    ["title", "label"]
        .iter()
        .find_map(|k| text_field(entry, k).filter(|t| !t.trim().is_empty()))
        .or_else(|| entry_name(entry))
}

fn adds(m: &Manifest, agents: Vec<String>) -> Adds {
    let c = &m.contribute;
    let mut slots = Vec::new();
    let mut push = |slot: &str, names: Vec<String>, n: usize| {
        if n > 0 {
            slots.push(SlotAdds {
                slot: slot.to_owned(),
                count: count(n),
                names,
            });
        }
    };
    for (slot, names) in c.titled() {
        let n = names.len();
        push(slot, names, n);
    }
    for (slot, list) in &c.other {
        push(
            slot,
            list.iter().filter_map(entry_title).collect(),
            list.len(),
        );
    }
    slots.sort_by(|a, b| a.slot.cmp(&b.slot));
    let offers = m
        .offer
        .iter()
        .map(|(name, spec)| Offer {
            id: format!("{}.{name}", m.id),
            kind: as_written(&spec.kind),
            accepts: spec.accepts.as_ref().and_then(as_written),
        })
        .collect();
    Adds {
        slots,
        tools: m.tools.clone(),
        agents,
        settings: count(m.settings.len()),
        offers,
    }
}

fn ordering(m: &Manifest) -> Vec<ContributionOrder> {
    let mut out = Vec::new();
    for (slot, list) in &m.contribute.other {
        for entry in list {
            let order = ContributionOrder {
                slot: slot.clone(),
                entry: entry_name(entry),
                priority: entry
                    .get("priority")
                    .and_then(Value::as_i64)
                    .and_then(|p| i32::try_from(p).ok()),
                before: entry_plugin_ids(entry, "before", &m.id),
                after: entry_plugin_ids(entry, "after", &m.id),
                conflicts: entry_plugin_ids(entry, "conflicts", &m.id),
            };
            let any = order.priority.is_some()
                || !order.before.is_empty()
                || !order.after.is_empty()
                || !order.conflicts.is_empty();
            if any {
                out.push(order);
            }
        }
    }
    out
}

/// The store page of `m`. `found` are the valid manifests of every plugin found (`m` among
/// them or not); `agents` the bare names of its agent files, which the host reads from disk;
/// `place` where Papote runs, for `unusableHere`.
pub fn details(
    m: &Manifest,
    found: &[&Manifest],
    agents: Vec<String>,
    place: &HostPlace,
) -> PluginDetails {
    let requires = m
        .requires
        .iter()
        .map(|(id, range)| {
            let there = found.iter().find(|o| o.id.as_str() == id);
            Requirement {
                plugin: id.clone(),
                range: range.clone(),
                installed: there.is_some(),
                name: there.map(|o| o.name.clone()),
                version: there.map(|o| o.version.clone()),
                satisfied: there.and_then(|o| satisfies(range, &o.version)),
            }
        })
        .collect();
    let required_by = found
        .iter()
        .filter(|o| o.id != m.id)
        .filter_map(|o| {
            o.requires.get(m.id.as_str()).map(|range| Dependent {
                plugin: o.id.to_string(),
                name: o.name.clone(),
                range: range.clone(),
            })
        })
        .collect();
    let s = &m.store;
    PluginDetails {
        id: m.id.to_string(),
        name: m.name.clone(),
        version: m.version.clone(),
        api: m.api,
        description: m.description.clone(),
        category: m.category.clone(),
        logo: m.logo.clone(),
        icon: m.icon.clone(),
        mark: m.mark.clone(),
        publisher: s.publisher.clone(),
        license: s.license.clone(),
        about: s.about.clone(),
        about_images: s.about_images.clone(),
        screenshots: s.screenshots.clone(),
        keywords: s.keywords.clone(),
        homepage: s.homepage.clone(),
        repository: s.repository.clone(),
        support: s.support.clone(),
        release_notes: s.release_notes.clone(),
        requires,
        required_by,
        ordering: ordering(m),
        permissions: m.permissions.clone(),
        unusable_here: place.unusable_for(m.backend.as_ref(), &m.permissions),
        program_flags: program_flags(&m.permissions),
        host_flags: host_flags(&m.permissions.host),
        backend: m.backend_kind(),
        program_checks: Vec::new(),
        requests: requests_of(m, &RiskSizes::shipped()),
        tools: tools_of(m),
        adds: adds(m, agents),
        power: m.power,
        ui: m.ui_claims(),
        warnings: m.warnings.clone(),
    }
}
