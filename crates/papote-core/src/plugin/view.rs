//! What the shell sees of a workspace's plugins: the `workspace/<slug>/plugins` topic.
//!
//! Its snapshot lists every plugin found, each saying whether it is added to the workspace
//! (`added`), with its state and, for an added one, the contributions the shell draws (tabs,
//! status items with their current value, card views, panes, commands, menu items, viewers,
//! search providers, link schemes, the views it lends to other plugins' view slots) and the
//! `workspaceHas` facts of their `when`. Patches:
//! `set ["plugins", id]` (the whole view, when the plugin is added or removed, or one that
//! requires it is, which changes its `requiredBy`; `null` when the key leaves the snapshot),
//! `set ["plugins", id, "state"]`, `set ["plugins", id, "error"]` and
//! `set ["plugins", id, "status", i, "value"]` (`i`: the item's index in `status`).

use super::added::{PluginGrant, PluginRef};
use super::contribute::{CardEntry, Side, StatusArea, StatusEntry, TabEntry, When};
use super::host::HostCapability;
use super::manifest::Manifest;
use super::names::{PluginId, check_icon, is_bidi_control};
use super::offer::SlotKind;
use super::power_ui::{FrameEntry, UiSection, ViewRuntime, is_true, yes};
use super::slots::{
    CommandEntry, FenceEntry, LinkEntry, MenuEntry, PaneEntry, SearchEntry, ViewerEntry,
    WorkingFolderEntry,
};
use super::store_page::Publisher;
use super::unusable::UnusableRoot;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// A plugin's process, as the shell shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum PluginState {
    /// Not started: it starts on the first call (tool, handler, status item).
    Idle,
    /// Starting: `initialize` and `tools/list` under way.
    Starting,
    /// Answering calls.
    Running,
    /// Its manifest was refused, it could not start, or it crashed; `error` says why.
    /// `plugin.restart` tries again.
    Failed,
    /// Stopped after it was idle for the workspace's `pluginIdleMinutes`: not a failure. Its
    /// tool list is still offered, and its next call starts it again.
    StoppedIdle,
    /// A plugin with no `backend`: views and data only.
    NoBackend,
}

impl PluginState {
    /// Whether it has no process and a call starts one: never started, or stopped idle.
    pub fn startable(self) -> bool {
        matches!(self, Self::Idle | Self::StoppedIdle)
    }
}

/// Tone of a status value; the shell maps it to its tokens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum Tone {
    /// Default.
    #[default]
    Neutral,
    /// Emphasis.
    Primary,
    /// Good news.
    Success,
    /// Needs a look.
    Warning,
    /// Something failed.
    Danger,
}

/// A status item's value, as its `handler` returns it and `status.changed` pushes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct StatusValue {
    /// The item's text; cut to 80 characters.
    pub text: String,
    /// Lucide name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// Colour.
    #[serde(default)]
    pub tone: Tone,
    /// Shown on hover.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tooltip: Option<String>,
    /// Opened on click: a link (`[[target]]` form without brackets) or a route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub link: Option<String>,
}

/// Longest status text kept, in characters.
pub const MAX_STATUS_TEXT: usize = 80;

/// Longest status tooltip kept, in characters.
pub const MAX_STATUS_TOOLTIP: usize = 500;

/// Longest status link kept, in bytes: a longer one is dropped, as a URL of the store page
/// is bounded ([`super::store_page::MAX_URL`]).
pub const MAX_STATUS_LINK: usize = super::store_page::MAX_URL;

/// Longest status icon, in bytes: a Lucide name or the path of the plugin's own `.svg`
/// ([`super::store_page::MAX_IMAGE_PATH`]).
const MAX_STATUS_ICON: usize = super::store_page::MAX_IMAGE_PATH;

impl StatusValue {
    /// Reads a value a plugin sent. It is published on `workspace/<slug>/plugins` to every
    /// window and sent again on every `status.changed`, so every field is bounded: the text
    /// and the tooltip are cut, a link too long is dropped (drawn as plain text, as the shell
    /// draws a link it refuses), and an icon that is not a Lucide name or the plugin's `.svg`
    /// refuses the value. A control character (but a tooltip's line breaks and tabs) or a bidi
    /// control in any field refuses it too.
    pub fn from_plugin(value: serde_json::Value) -> Result<Self, String> {
        let mut v: StatusValue = serde_json::from_value(value).map_err(|e| e.to_string())?;
        v.text = cut(&v.text, MAX_STATUS_TEXT);
        v.tooltip = v.tooltip.map(|t| cut(&t, MAX_STATUS_TOOLTIP));
        v.link = v.link.filter(|l| l.len() <= MAX_STATUS_LINK);
        if let Some(icon) = &v.icon {
            if icon.len() > MAX_STATUS_ICON {
                return Err(format!("an icon over {MAX_STATUS_ICON} bytes"));
            }
            check_icon(icon)?;
        }
        let fields = [
            ("text", Some(&v.text), false),
            ("tooltip", v.tooltip.as_ref(), true),
            ("link", v.link.as_ref(), false),
        ];
        for (name, text, multiline) in fields {
            let allowed = |c: char| multiline && matches!(c, '\n' | '\r' | '\t');
            let bad = text.and_then(|t| {
                t.chars()
                    .find(|&c| (c.is_control() && !allowed(c)) || is_bidi_control(c))
            });
            if let Some(c) = bad {
                return Err(format!("a {name} holding U+{:04X}", c as u32));
            }
        }
        Ok(v)
    }
}

/// `text` cut to `max` characters.
fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// A `shell.status` item and its current value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StatusView {
    /// Bare id; `plugin.refreshStatus` takes it.
    pub id: String,
    /// Names it in settings and tooltips.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// Lucide name or the plugin's `.svg`, before a value gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// Which end of the bar; ignored when `area` is `header` or `workspace`.
    pub side: Side,
    /// The status bar or the top bar (`header`: drawn at its end, after the tabs;
    /// `workspace`: right after the workspace switcher, before the tabs).
    pub area: StatusArea,
    /// Set for a view item: draw this module in a worker. `value` then stays `null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub view: Option<String>,
    /// When it shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub when: Option<When>,
    /// For a handler item: the last value, `null` until the plugin gave one.
    pub value: Option<StatusValue>,
    /// Where a view item's module runs: a worker (absent) or, for a power plugin, the page.
    #[serde(default, skip_serializing_if = "ViewRuntime::is_worker")]
    #[ts(as = "Option<ViewRuntime>", optional)]
    pub runtime: ViewRuntime,
    /// A page view is drawn in a shadow root of its own unless this is `false`; absent when true.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    #[ts(as = "Option<bool>", optional)]
    pub shadow: bool,
}

/// A menu place a plugin offers, as `shell.menu` entries name it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MenuPlace {
    /// Full name, `<plugin>.<offer name>` (`files.editor-selection`).
    pub place: String,
    /// The names of the facts its `context` gives, sorted. The facts every place gives
    /// (`workspace`, `plugin`) are not listed: they are the same at every place.
    pub context: Vec<String>,
}

impl MenuPlace {
    /// The menu places `m` offers, sorted by place.
    pub fn offered_by(m: &Manifest) -> Vec<Self> {
        m.offer
            .iter()
            .filter(|(_, entry)| entry.kind == SlotKind::Menu)
            .map(|(name, entry)| Self {
                place: format!("{}.{name}", m.id.as_str()),
                context: entry.context.keys().cloned().collect(),
            })
            .collect()
    }
}

impl StatusView {
    /// The item as the manifest declares it, without a value.
    pub fn from_entry(entry: &StatusEntry) -> Self {
        Self {
            id: entry.id.clone(),
            title: entry.title.clone(),
            icon: entry.icon.clone(),
            side: entry.side,
            area: entry.area,
            view: entry.view.clone(),
            when: entry.when.clone(),
            value: None,
            runtime: entry.runtime,
            shadow: entry.shadow,
        }
    }
}

/// One plugin of the workspace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginView {
    /// Its id; for a refused manifest `folder:<name>`, which can never equal an id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Semver.
    pub version: String,
    /// Display text.
    pub description: String,
    /// Catalogue category, as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub category: Option<String>,
    /// The logo's path for `plugin.asset`; absent when none, or dropped (see `warnings`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub logo: Option<String>,
    /// The manifest's `icon`: a Lucide name the shell draws on the plugin's tile, or an `.svg`
    /// path; absent when it declares none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// The manifest's `mark`, the tangram tile the shell draws after `logo` and before `icon`;
    /// absent when it declares none or it was dropped (see `warnings`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub mark: Option<super::mark::PluginMark>,
    /// Who publishes it, as the manifest says: display only, never a trust mark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub publisher: Option<Publisher>,
    /// Search keywords.
    pub keywords: Vec<String>,
    /// Where it comes from: a local folder (with the installed plugin of the same id it
    /// shadows, if any) or its installed version, with that version's origin. A refused
    /// manifest has its folder's origin; an added plugin no longer found reads as local.
    /// Always sent; optional in TypeScript only so views built before it (the shell's test
    /// fixtures) still type, absent reading as local.
    #[serde(default)]
    #[ts(as = "Option<super::install::PluginOrigin>", optional)]
    pub origin: super::install::PluginOrigin,
    /// Why parts of the manifest were dropped (an invalid store key, a missing image), one
    /// line each; the plugin still loads. Shown on its settings page.
    pub warnings: Vec<String>,
    /// What was granted when it was added to this workspace; `null` when it is not added
    /// (available: it runs nothing and draws nothing here until added).
    pub added: Option<PluginGrant>,
    /// The host capabilities its views may use here: the grant's `permissions.host`, as
    /// recorded when it was added (never the manifest's, which may have grown since); empty
    /// when not added. The shell's `ui-capture` and the desktop app's global key act only for
    /// a plugin whose list holds what they need.
    pub host: Vec<HostCapability>,
    /// The `files.*` roots it could not start with here, with why (`os`, `appData`, `noHome` when
    /// the machine has no home folder for a `${home}` root, `noFolder` when this workspace has
    /// no folder for a `${workspace}` root), so the settings page says why an added plugin
    /// fails to start before it does.
    ///
    /// Judged on its grant when added (what it starts with), else on its manifest (what adding
    /// would grant). Empty for a refused manifest, a plugin whose folder is gone, one whose
    /// manifest, as loaded, has no backend, and one judged native: by the kind its grant
    /// recorded when added (the only kind a start allows), else by its manifest's (only `wasm`
    /// starts sandboxed). Computed by the core
    /// ([`super::unusable::HostPlace::unusable_for`]); republished by `set ["plugins", id]`
    /// when the workspace gains or loses its folder.
    pub unusable_here: Vec<UnusableRoot>,
    /// The plugins added to this workspace whose `requires` names this one, in the order
    /// added: while it is not empty, `plugin.remove` of this one is refused (`required-by`).
    /// Kept current by `set ["plugins", id]` whenever a plugin that requires it is added or
    /// removed.
    pub required_by: Vec<PluginRef>,
    /// Process state.
    pub state: PluginState,
    /// Its manifest's `backend.keepAlive`: its process is never stopped for idleness (nor, with
    /// a runner, its programs), so the shell marks it as one that keeps running. False without
    /// a backend or a readable manifest.
    #[serde(default)]
    pub keep_alive: bool,
    /// Its manifest's `experimental`: the Marketplace lists it only while Settings ›
    /// Experimental's "Experimental plugins" is on, marked so. False without a readable
    /// manifest. Optional in TypeScript, absent reading as false.
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub experimental: bool,
    /// Why it failed: the manifest's fault, or the exit and the end of its stderr.
    pub error: Option<String>,
    /// `shell.tab` entries, in manifest order; empty when not added.
    pub tabs: Vec<TabEntry>,
    /// `shell.status` items, in manifest order (patched by index); empty when not added.
    pub status: Vec<StatusView>,
    /// `conversation.card` entries: the view for each card kind of this plugin; empty when
    /// not added.
    pub cards: Vec<CardEntry>,
    /// `shell.pane` entries, in manifest order; empty when not added.
    pub panes: Vec<PaneEntry>,
    /// `shell.command` entries, in manifest order; empty when not added.
    pub commands: Vec<CommandEntry>,
    /// `shell.menu` items, in manifest order; empty when not added.
    pub menus: Vec<MenuEntry>,
    /// The menu places this plugin offers (its `offer` entries of kind `menu`), with the
    /// facts each gives: what Settings › Prepared conversations needs to list a place's
    /// placeholders and check a preset's prompt there, since `offer` is not otherwise sent.
    /// Sorted by place; empty when not added. Always sent; optional in TypeScript only so the
    /// shell's fixtures built before it still type.
    #[serde(default)]
    #[ts(as = "Option<Vec<MenuPlace>>", optional)]
    pub menu_places: Vec<MenuPlace>,
    /// `shell.viewer` entries, in manifest order; empty when not added.
    pub viewers: Vec<ViewerEntry>,
    /// `shell.search` providers, in manifest order; empty when not added.
    pub search: Vec<SearchEntry>,
    /// `shell.link` schemes this plugin opens; empty when not added.
    pub links: Vec<LinkEntry>,
    /// `shell.fence` entries: the fence languages its render frames draw; empty when not added.
    #[serde(default)]
    #[ts(as = "Option<Vec<FenceEntry>>", optional)]
    pub fences: Vec<FenceEntry>,
    /// `conversation.workingFolder`: the prefix of the methods this plugin answers when it
    /// gives conversations their own folder (at most one entry); empty when not added. The
    /// shell shows the new-conversation switch when an added plugin has one.
    #[serde(default)]
    #[ts(as = "Option<Vec<WorkingFolderEntry>>", optional)]
    pub working_folder: Vec<WorkingFolderEntry>,
    /// The views it lends to other plugins' view slots (a Dashboard panel), slot by slot,
    /// each in manifest order: what a `ui-slot` naming `<this id>.<entry id>` runs. Only for a
    /// slot a plugin found offers as a `view` slot; empty when not added. Whether one is
    /// offered now is the owner's to ask (`slot.list`).
    #[serde(default)]
    pub slot_views: Vec<super::slot_view::SlotViewEntry>,
    /// The one fact of `when` the shell cannot see: for each path any `when.workspaceHas` of
    /// this plugin names, whether it exists in the workspace folder (all false without a
    /// folder). Read when the view is built (the snapshot, an add or remove, a change of
    /// folder): a path created later shows only at the next of those. Empty when not added.
    pub workspace_has: BTreeMap<String, bool>,
    /// Its settings in this workspace, as last read from its settings file: the values the
    /// plugin gets (`when.setting` reads `values`) and what the settings page shows about the
    /// file. Patched at `["plugins", id, "settings"]` whenever the file or an approval changes
    /// them. `null` when not added.
    pub settings: Option<super::settings::PluginSettings>,
    /// Its manifest's `ui`, how it changes Papote's own interface: only when it is added and its
    /// grant records `power` (never the manifest's word alone), else `null`. The shell applies
    /// it only while the plugin is on, and never in safe mode.
    #[serde(default)]
    pub ui: Option<UiSection>,
    /// Its manifest's `frames`: what a `ui-frame` its views embed may be allowed, by origin (the
    /// origin itself must be in the grant's `permissions.embed`). Empty when not added.
    #[serde(default)]
    pub frames: BTreeMap<String, FrameEntry>,
}

/// Snapshot of `workspace/<slug>/plugins`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginsSnapshot {
    /// Keyed by plugin id, or `folder:<name>` for a refused manifest. Patched (`set`) at
    /// `["plugins", key]` with the whole view; `null` when the key is gone (an uninstalled
    /// plugin, a removed folder). A snapshot the host builds holds no `null`, but the server's
    /// copy of a watched topic keeps them, so a client treats `null` as absent, as in
    /// [`crate::view::WorkspacesSnapshot`].
    pub plugins: BTreeMap<String, Option<PluginView>>,
}

impl PluginsSnapshot {
    /// The view under `key`; `None` when absent or gone.
    pub fn get(&self, key: &str) -> Option<&PluginView> {
        self.plugins.get(key).and_then(Option::as_ref)
    }

    /// The views present, in key order, the gone ones left out.
    pub fn views(&self) -> impl Iterator<Item = &PluginView> {
        self.plugins.values().flatten()
    }
}

/// Paths of the patches, so the host and the shell agree.
pub mod paths {
    use super::PluginId;
    use crate::path;
    use crate::view::PathSeg;

    /// `["plugins", key]`: the whole view of a plugin (or a refused folder's key).
    pub fn plugin(key: &str) -> Vec<PathSeg> {
        path!["plugins", key]
    }

    /// `["plugins", id, "settings"]`.
    pub fn settings(id: &PluginId) -> Vec<PathSeg> {
        path!["plugins", id.as_str(), "settings"]
    }

    /// `["plugins", id, "state"]`.
    pub fn state(id: &PluginId) -> Vec<PathSeg> {
        path!["plugins", id.as_str(), "state"]
    }

    /// `["plugins", id, "error"]`.
    pub fn error(id: &PluginId) -> Vec<PathSeg> {
        path!["plugins", id.as_str(), "error"]
    }

    /// `["plugins", id, "status", index, "value"]`.
    pub fn status_value(id: &PluginId, index: usize) -> Vec<PathSeg> {
        path!["plugins", id.as_str(), "status", index, "value"]
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
