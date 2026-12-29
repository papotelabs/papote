//! The manifest's `contribute` map, keyed by slot id `<owner>.<name>` (wiki: Plugin manifest,
//! 4. Contributions). Field lists are the wiki's *proposed* ones.
//!
//! Typed and served now: `shell.tab`, `shell.status`, `conversation.card`, and the slots Files
//! needs, `shell.pane`, `shell.command`, `shell.menu`, `shell.viewer`, `shell.search`,
//! `shell.link` ([`super::slots`]), and `shell.fence` (fenced blocks drawn by a plugin's render
//! frame, wiki: Diagrams plugin) and `shell.widget` (views other views may place, served in
//! the plugin's `slotViews`, [`super::slot_view`]) and `conversation.workingFolder` (one
//! `{ handler }`, the prefix of the methods the core calls, [`super::working_folder`]). A slot
//! of another plugin is kept as written (a soft dependency, inactive while that plugin is
//! absent).

use super::names::RESERVED_IDS;
pub use super::power_ui::ViewRuntime;
use super::power_ui::{is_true, yes};
use super::slots::{
    CommandEntry, FenceEntry, LinkEntry, MenuEntry, PaneEntry, SearchEntry, VIEWERS_SUBMENU,
    ViewerEntry, WidgetEntry, WorkingFolderEntry,
};
pub use super::tab_places::TabPlace;
pub use super::when::{ContextFact, When};
pub use parse_map::{CORE_SLOTS, check_tabs_after, parse};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

/// A `shell.tab` entry: a page in the work area with a header tab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct TabEntry {
    /// Bare id, unique among the plugin's tabs; the tab's route is `/w/<ws>/<id>`.
    pub id: String,
    /// The header tab's label.
    pub title: String,
    /// Lucide name or the plugin's `.svg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// The plugin whose tabs this tab follows; ignored when that plugin is absent. A valid
    /// plugin id other than the plugin's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub after: Option<String>,
    /// The view module drawing the page, relative to the plugin folder.
    pub view: String,
    /// The view acts for the person: what the plugin asks of the core while serving its
    /// `plugin.call` may act on their behalf (their browser page with `browser.person`, their
    /// terminals with `terminal.person`, their runs with `run.person`). `false` when absent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub acts_for_person: bool,
    /// When it shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub when: Option<When>,
    /// Where the view runs: a worker (absent) or, for a power plugin, the page.
    #[serde(default, skip_serializing_if = "ViewRuntime::is_worker")]
    #[ts(as = "Option<ViewRuntime>", optional)]
    pub runtime: ViewRuntime,
    /// A page view is drawn in a shadow root of its own unless this is `false`; absent when true.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    #[ts(as = "Option<bool>", optional)]
    pub shadow: bool,
    /// The elements of its view a person asks about, which `papote.find_place` offers as
    /// `show:` links (wiki: Show links, Plugin tabs); at most 32, anchors unique among the
    /// plugin's places.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<TabPlace>>", optional)]
    pub places: Vec<TabPlace>,
}

/// Which end of the status bar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum Side {
    /// Left end.
    Left,
    /// Right end (the default).
    #[default]
    Right,
}

/// Where a `shell.status` item is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum StatusArea {
    /// The status bar, at the end `side` names (the default).
    #[default]
    Status,
    /// The end of the top bar, after the tabs; `side` is ignored there.
    Header,
    /// The top bar right after the workspace switcher, before the header tabs; `side` is
    /// ignored there.
    Workspace,
}

/// A `shell.status` entry: **either** a `handler` (the backend gives `{ text, icon, tone,
/// tooltip, link }`, drawn by the shell) **or** a `view` (drawn in a worker).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct StatusEntry {
    /// Bare id, unique among the plugin's status items.
    pub id: String,
    /// Names it in settings and tooltips.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// Lucide name or the plugin's `.svg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// Method on the backend returning the item's value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub handler: Option<String>,
    /// A view module drawing the item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub view: Option<String>,
    /// The `view` acts for the person, as a tab's `actsForPerson` does; refused on a
    /// `handler` item, which has no view.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub acts_for_person: bool,
    /// Which end of the bar.
    #[serde(default)]
    pub side: Side,
    /// The status bar (default), the end of the top bar, or the top bar after the workspace
    /// switcher.
    #[serde(default)]
    pub area: StatusArea,
    /// When it shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub when: Option<When>,
    /// Where the `view` runs, as a tab's `runtime`; a `handler` item has no page runtime.
    #[serde(default, skip_serializing_if = "ViewRuntime::is_worker")]
    #[ts(as = "Option<ViewRuntime>", optional)]
    pub runtime: ViewRuntime,
    /// As a tab's `shadow`.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    #[ts(as = "Option<bool>", optional)]
    pub shadow: bool,
}

/// A `conversation.card` entry: the view drawing cards of `kind` from this plugin's results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct CardEntry {
    /// The kind a tool result names in `_meta["papote/card"].kind`.
    pub kind: String,
    /// The view module.
    pub view: String,
    /// Where the view runs, as a tab's `runtime`.
    #[serde(default, skip_serializing_if = "ViewRuntime::is_worker")]
    #[ts(as = "Option<ViewRuntime>", optional)]
    pub runtime: ViewRuntime,
    /// As a tab's `shadow`.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    #[ts(as = "Option<bool>", optional)]
    pub shadow: bool,
}

/// The parsed `contribute` map.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Contributions {
    /// `shell.tab`.
    pub tabs: Vec<TabEntry>,
    /// `shell.status`.
    pub status: Vec<StatusEntry>,
    /// `conversation.card`.
    pub cards: Vec<CardEntry>,
    /// `shell.pane`.
    pub panes: Vec<PaneEntry>,
    /// `shell.command`.
    pub commands: Vec<CommandEntry>,
    /// `shell.menu`.
    pub menus: Vec<MenuEntry>,
    /// `shell.viewer`.
    pub viewers: Vec<ViewerEntry>,
    /// `shell.search`.
    pub search: Vec<SearchEntry>,
    /// `shell.link`.
    pub links: Vec<LinkEntry>,
    /// `shell.fence`.
    pub fences: Vec<FenceEntry>,
    /// `shell.widget`.
    pub widgets: Vec<WidgetEntry>,
    /// `conversation.workingFolder`: kind *one*, so at most one entry.
    pub working_folder: Vec<WorkingFolderEntry>,
    /// Other slots, core or another plugin's, as written: kept, not served yet.
    pub other: BTreeMap<String, Vec<Value>>,
}

impl Contributions {
    /// Every view path any contribution names (the views the core may hand to the shell).
    pub fn views(&self) -> BTreeSet<&str> {
        let mut out: BTreeSet<&str> = BTreeSet::new();
        out.extend(self.tabs.iter().map(|t| t.view.as_str()));
        out.extend(self.status.iter().filter_map(|s| s.view.as_deref()));
        out.extend(self.cards.iter().map(|c| c.view.as_str()));
        out.extend(self.panes.iter().map(|p| p.view.as_str()));
        out.extend(self.viewers.iter().map(|v| v.view.as_str()));
        out.extend(self.widgets.iter().map(|w| w.view.as_str()));
        out.extend(self.lent_views());
        out
    }

    /// Every render frame module a `shell.fence` entry names: handed to the shell like a view,
    /// with a larger size limit (wiki: Diagrams plugin › The core: render frames).
    pub fn frames(&self) -> BTreeSet<&str> {
        self.fences.iter().map(|f| f.frame.as_str()).collect()
    }

    /// The `view` of each entry lent to another plugin's slot (a Dashboard panel): checked
    /// when the manifest is read ([`parse`]), so the shell may load it when the
    /// owner's view hosts it.
    pub fn lent_views(&self) -> impl Iterator<Item = &str> {
        self.other
            .iter()
            .filter(|(slot, _)| !is_core_slot(slot))
            .flat_map(|(_, list)| list)
            .filter_map(|e| e.get("view")?.as_str())
    }

    /// Every backend method a served contribution names: a manifest with any needs a backend.
    pub fn handlers(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        out.extend(self.status.iter().filter_map(|s| s.handler.as_deref()));
        out.extend(
            self.panes
                .iter()
                .filter_map(|p| Some(p.badge.as_ref()?.handler.as_str())),
        );
        out.extend(self.commands.iter().filter_map(|c| c.handler.as_deref()));
        out.extend(self.menus.iter().filter_map(|m| m.handler.as_deref()));
        out.extend(
            self.menus
                .iter()
                .filter_map(|m| m.submenu.as_deref())
                .filter(|s| *s != VIEWERS_SUBMENU),
        );
        out.extend(self.search.iter().map(|s| s.handler.as_str()));
        for l in &self.links {
            out.push(&l.handler);
            out.extend(l.preview.as_deref());
        }
        // The prefix of the working-folder methods: the plugin needs a backend to answer them.
        out.extend(self.working_folder.iter().map(|w| w.handler.as_str()));
        out
    }

    /// Every `when` of a served contribution.
    pub fn whens(&self) -> impl Iterator<Item = &When> {
        let tabs = self.tabs.iter().filter_map(|t| t.when.as_ref());
        let status = self.status.iter().filter_map(|s| s.when.as_ref());
        let panes = self.panes.iter().filter_map(|p| p.when.as_ref());
        let commands = self.commands.iter().filter_map(|c| c.when.as_ref());
        let menus = self.menus.iter().filter_map(|m| m.when.as_ref());
        let search = self.search.iter().filter_map(|s| s.when.as_ref());
        let widgets = self.widgets.iter().filter_map(|w| w.when.as_ref());
        tabs.chain(status)
            .chain(panes)
            .chain(commands)
            .chain(menus)
            .chain(search)
            .chain(widgets)
    }

    /// The typed slots after the first three, each with its entries' names (`id`, or the
    /// scheme of a link), for the add card and the store page.
    pub fn named(&self) -> [(&'static str, Vec<String>); 9] {
        fn ids<T>(list: &[T], id: impl Fn(&T) -> String) -> Vec<String> {
            list.iter().map(id).collect()
        }
        [
            ("shell.pane", ids(&self.panes, |p| p.id.clone())),
            ("shell.command", ids(&self.commands, |c| c.id.clone())),
            ("shell.menu", ids(&self.menus, |m| m.id.clone())),
            ("shell.viewer", ids(&self.viewers, |v| v.id.clone())),
            ("shell.search", ids(&self.search, |s| s.id.clone())),
            ("shell.link", ids(&self.links, |l| l.scheme.clone())),
            ("shell.fence", ids(&self.fences, |f| f.id.clone())),
            ("shell.widget", ids(&self.widgets, |w| w.id.clone())),
            (
                "conversation.workingFolder",
                ids(&self.working_folder, |w| w.handler.clone()),
            ),
        ]
    }

    /// Every typed slot with its entries' words, as a person reads them on the store page: an
    /// entry's title when the manifest gives one, else its name as [`Self::named`] has it (a
    /// card's `kind`, a link's `scheme`). A menu item with no title of its own takes its
    /// command's, as the shell draws it.
    pub fn titled(&self) -> [(&'static str, Vec<String>); 12] {
        fn words<T>(list: &[T], word: impl Fn(&T) -> String) -> Vec<String> {
            list.iter().map(word).collect()
        }
        fn or_id(title: Option<&String>, id: &str) -> String {
            title.map_or_else(|| id.to_owned(), Clone::clone)
        }
        let command_title = |id: &str| {
            self.commands
                .iter()
                .find(|c| c.id == id)
                .map(|c| c.title.clone())
        };
        let menu = |m: &MenuEntry| {
            m.title
                .clone()
                .or_else(|| m.command.as_deref().and_then(command_title))
                .unwrap_or_else(|| m.id.clone())
        };
        [
            ("shell.tab", words(&self.tabs, |t| t.title.clone())),
            (
                "shell.status",
                words(&self.status, |s| or_id(s.title.as_ref(), &s.id)),
            ),
            ("conversation.card", words(&self.cards, |k| k.kind.clone())),
            ("shell.pane", words(&self.panes, |p| p.title.clone())),
            ("shell.command", words(&self.commands, |c| c.title.clone())),
            ("shell.menu", words(&self.menus, menu)),
            ("shell.viewer", words(&self.viewers, |v| v.title.clone())),
            ("shell.search", words(&self.search, |s| s.title.clone())),
            ("shell.link", words(&self.links, |l| l.scheme.clone())),
            (
                "shell.fence",
                words(&self.fences, |f| or_id(f.title.as_ref(), &f.id)),
            ),
            (
                "shell.widget",
                words(&self.widgets, |w| or_id(w.title.as_ref(), &w.id)),
            ),
            (
                "conversation.workingFolder",
                words(&self.working_folder, |w| w.handler.clone()),
            ),
        ]
    }
}

/// Whether `slot` is one of the core's (`shell.*`, `conversation.*`), not a plugin's.
pub(super) fn is_core_slot(slot: &str) -> bool {
    slot.split_once('.')
        .is_some_and(|(o, _)| RESERVED_IDS.contains(&o))
}

#[path = "contribute_parse.rs"]
mod parse_map;
