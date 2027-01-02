//! The entries of the core slots, typed: `shell.pane`, `shell.command`, `shell.menu`,
//! `shell.viewer`, `shell.search`, `shell.link` (wiki: Plugin manifest, The slots Files needs:
//! field lists; the choices made where they were open are under its "As built in the MVP"),
//! then `shell.fence` (wiki: Diagrams plugin), `shell.widget` with the [`PropType`] of its
//! props, and `conversation.workingFolder` (wiki: Core slot handlers). [`KeyList`] is a
//! command's `keys`, one binding or a list.
//!
//! Each entry is read strictly (an unknown key refuses the manifest) and served to the shell
//! as written, in the plugin's view. Calling a `handler` goes through `plugin.call`, as a
//! status item's does; what the shell draws and when is the shell's.

use super::power_ui::{ViewRuntime, is_true, yes};
use super::prepared::PreparedConversation;
use super::when::When;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use ts_rs::TS;

/// Link schemes no plugin may open: the core's own (wiki: Core slot handlers, Reserved
/// schemes), and those that run or embed content (`javascript`, `vbscript`, `data`, `blob`),
/// which the shell never draws as a link.
pub const RESERVED_SCHEMES: [&str; 7] = [
    "conversation",
    "show",
    "papote",
    "javascript",
    "vbscript",
    "data",
    "blob",
];

/// The `submenu` value listing the `shell.viewer` matches of the item.
pub const VIEWERS_SUBMENU: &str = "core:viewers";

/// A `shell.pane` entry: one pane in a tab's left column (`bar: "tab:<tab id>"`) or the right
/// bar (`bar: "right"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PaneEntry {
    /// Bare id, unique among the plugin's panes; the address names it `<plugin>:<id>`.
    pub id: String,
    /// The rail button's label and the pane's heading.
    pub title: String,
    /// Lucide name or the plugin's `.svg`: the rail button.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// `tab:<tab id>`, the tab as its address names it (any plugin's), or `right`.
    #[ts(type = "\"right\" | `tab:${string}`")]
    pub bar: String,
    /// The view module drawing the pane; its context is `{ tab, route }`.
    pub view: String,
    /// The view acts for the person, as a tab's `actsForPerson` does.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub acts_for_person: bool,
    /// Position in the column; lower first. Absent: after the ordered ones, the owner's first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub order: Option<i32>,
    /// A badge on the rail button, given by a handler.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub badge: Option<PaneBadge>,
    /// Hides the pane and its rail button; the badge does not depend on it.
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
}

/// `shell.pane`'s `badge`: a handler returning `{ text, tone }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PaneBadge {
    /// Method on the backend.
    pub handler: String,
}

/// A `shell.command` entry: a command of the Ctrl K palette, maybe bound to keys.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct CommandEntry {
    /// Bare id, unique among the plugin's commands.
    pub id: String,
    /// The palette row.
    pub title: String,
    /// Lucide name or the plugin's `.svg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// Default bindings (`Mod+P`); the manifest may give one string or a list. Reserved keys
    /// are already dropped (the plugin's `warnings` say so).
    #[serde(default)]
    #[ts(type = "Array<string>")]
    pub keys: KeyList,
    /// Method on the backend run by the command. Exactly one of `handler`, `link` and `event`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub handler: Option<String>,
    /// A link or an in-app route the command opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub link: Option<String>,
    /// A notice name (a bare id): running the command sends the plugin's own running views
    /// the notice `{ name: event, data: { source: "key" | "palette" | "global", capture? } }`,
    /// so a plugin with views and no backend needs no runner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub event: Option<String>,
    /// Its keys also fire while Papote is not in front, in the desktop app (a browser ignores
    /// it). The reader requires `keys` and `permissions.host` `globalKey`; the shell still
    /// checks the plugin's served `host` before registering the key.
    #[serde(default)]
    pub global: bool,
    /// Focus scope its keys fire in: `global` (absent), `palette`, `editor`, `list`, or a
    /// view's own `<plugin>.<name>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub scope: Option<String>,
    /// Group heading in the palette and the shortcuts page; free text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub group: Option<String>,
    /// When it is listed and its keys fire.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub when: Option<When>,
}

/// A `shell.menu` entry: an item of a right-click or `⋯` menu at `place`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct MenuEntry {
    /// Bare id, unique among the plugin's menu items.
    pub id: String,
    /// `tab:<tab id>/title`, `pane:<pane>/title`, `pane:<pane>/item` (`<pane>`: a bare id, the
    /// plugin's own, or `<plugin>:<id>`), `conversation/message`, `conversation/item` (a
    /// conversation's own menu: its row, its `⋯` menu, the open conversation's header;
    /// `handler`, `command` and `copy` items only; facts `conversation`, `title`, `workPlace`,
    /// `folder`), an owner-named menu `<plugin>.<name>`, or `start` (the New-conversation
    /// form's wand; presets only) or `new-menu` (the conversation list's New menu; presets only).
    /// May be left out of a `prepared` item that sets `places`; once read it always holds the
    /// first place.
    #[serde(default)]
    pub place: String,
    /// A `prepared` item only: the places it is offered, one or more (each a `place` form). Set
    /// instead of `place`; once read, a `prepared` item always has it, a lone `place` as a list
    /// of one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<String>>")]
    pub places: Vec<String>,
    /// The label; may be absent only with `command`, whose title is the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// Lucide name or the plugin's `.svg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// The `id` of this plugin's own `shell.command` the item runs. Exactly one of `command`,
    /// `handler`, `submenu`, `prepared` and `copy`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub command: Option<String>,
    /// Method called with `{ workspace, place, context, item }`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub handler: Option<String>,
    /// `core:viewers`, or a method returning the submenu's items; the item itself then does
    /// nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub submenu: Option<String>,
    /// A preset: the item starts a new conversation with a setup and a prompt filled from the
    /// place's facts, left in the composer, never sent. Its icon defaults to the shell's wand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub prepared: Option<PreparedConversation>,
    /// The item puts one of the place's facts on the clipboard, written by the shell in the
    /// person's click: no backend is involved. Needs `permissions.host` `clipboard.write`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub copy: Option<MenuCopy>,
    /// Sort key inside the plugin's block; free text. Absent: declaration order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub group: Option<String>,
    /// Higher first inside a group.
    #[serde(default)]
    pub priority: i32,
    /// Drawn as dangerous (Delete…).
    #[serde(default)]
    pub danger: bool,
    /// Display only: a key the owner's view handles itself (`F2`). With `command`, the
    /// command's keys are shown instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub keys: Option<String>,
    /// When it shows; may use `context`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub when: Option<When>,
}

impl MenuEntry {
    /// Every place the item is offered, as written: `places`, else the lone `place`.
    pub fn each_place(&self) -> impl Iterator<Item = &str> {
        let lone =
            (self.places.is_empty() && !self.place.is_empty()).then_some(self.place.as_str());
        self.places.iter().map(String::as_str).chain(lone)
    }

    /// Makes `place` the first place and, for a `prepared` item, `places` the whole list.
    pub(super) fn normalize_places(&mut self) {
        if self.places.is_empty() && !self.place.is_empty() && self.prepared.is_some() {
            self.places = vec![self.place.clone()];
        }
        if let Some(first) = self.places.first() {
            self.place.clone_from(first);
        }
    }
}

/// What a `copy` menu item puts on the clipboard: the string fact `fact` of the place's
/// context (an item whose fact is missing or not a string copies nothing and says so).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct MenuCopy {
    /// The fact's name (`path`, `name`).
    pub fact: String,
    /// The fact is a path relative to the workspace folder, `/`-separated: the shell copies it
    /// joined to the folder, with the folder's own separators.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub absolute: bool,
}

/// A `shell.viewer` entry: a view that shows a file type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ViewerEntry {
    /// Bare id, unique among the plugin's viewers; chosen as `<plugin>.<id>`.
    pub id: String,
    /// Its name in "Open with…".
    pub title: String,
    /// Lucide name or the plugin's `.svg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// What it shows.
    #[serde(rename = "match")]
    #[ts(rename = "match")]
    pub matches: ViewerMatch,
    /// The view module; its context is `{ name, path?, mime, size?, source }`.
    pub view: String,
    /// The view acts for the person, as a tab's `actsForPerson` does.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub acts_for_person: bool,
    /// Tie-break between viewers of the same specificity; higher first.
    #[serde(default)]
    pub priority: i32,
    /// Where the view runs, as a pane's `runtime`.
    #[serde(default, skip_serializing_if = "ViewRuntime::is_worker")]
    #[ts(as = "Option<ViewRuntime>", optional)]
    pub runtime: ViewRuntime,
    /// As a pane's `shadow`.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    #[ts(as = "Option<bool>", optional)]
    pub shadow: bool,
}

/// A `shell.fence` entry: draws the fenced blocks of `langs` in every Markdown document, by the
/// plugin's render frame `frame` (wiki: Diagrams plugin › The core: `shell.fence`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct FenceEntry {
    /// Bare id, unique among the plugin's fences; chosen as `<plugin>.<id>`.
    pub id: String,
    /// Its name in Settings, when two plugins draw a language.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// Fence languages, lower case (`mermaid`).
    pub langs: Vec<String>,
    /// The render frame module that draws them, relative to the plugin folder.
    pub frame: String,
    /// Tie-break between plugins drawing the same language; higher first.
    #[serde(default)]
    pub priority: i32,
}

/// The type of one prop a `shell.widget` declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PropType {
    /// A JSON string.
    String,
    /// Any JSON number.
    Number,
    /// A JSON number without a fraction.
    Integer,
    /// `true` or `false`.
    Boolean,
    /// A JSON object.
    Object,
    /// A JSON array.
    Array,
}

/// A `shell.widget` entry: a view other views may place (`<ui-slot slot="shell.widget"
/// contribution="<plugin>.<id>">`), passing it the props it declares.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct WidgetEntry {
    /// Bare id, unique among the plugin's widgets; placed as `<plugin>.<id>`.
    pub id: String,
    /// Its name, where a place lists widgets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// Lucide name or the plugin's `.svg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// The view module, relative to the plugin folder.
    pub view: String,
    /// The props the placing view passes, by field name.
    pub props: std::collections::BTreeMap<String, PropType>,
    /// When it is offered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub when: Option<When>,
    /// Where the view runs, as a pane's `runtime`.
    #[serde(default, skip_serializing_if = "ViewRuntime::is_worker")]
    #[ts(as = "Option<ViewRuntime>", optional)]
    pub runtime: ViewRuntime,
    /// As a pane's `shadow`.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    #[ts(as = "Option<bool>", optional)]
    pub shadow: bool,
}

/// `shell.viewer`'s `match`: it matches when either list does. At least one is not empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ViewerMatch {
    /// `type/subtype`, or `type/*`.
    #[serde(default)]
    pub mime: Vec<String>,
    /// Globs on the path, such as `*.csv` or `data/**`.
    #[serde(default)]
    pub glob: Vec<String>,
}

/// A `shell.search` entry: a provider of Ctrl K results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct SearchEntry {
    /// Bare id, unique among the plugin's providers.
    pub id: String,
    /// The default group heading of its results.
    pub title: String,
    /// Lucide name or the plugin's `.svg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// Method called with `{ workspace, query, seq, limit, context }` for each query.
    pub handler: String,
    /// When the provider is asked at all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub when: Option<When>,
}

/// A `shell.link` entry: this plugin opens the links of `scheme`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct LinkEntry {
    /// Lowercase, without the `:`; unique among the plugin's schemes, never the core's.
    pub scheme: String,
    /// Method resolving a batch `{ workspace, links }` to `{ results }`.
    pub handler: String,
    /// Method returning a hover preview `{ title, summary, icon, meta }` for `{ workspace, link }`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub preview: Option<String>,
}

/// A `conversation.workingFolder` entry: this plugin gives a conversation its own working
/// folder. Kind *one*: a plugin has at most one entry, and in a workspace the first plugin
/// added that fills the slot is the filler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct WorkingFolderEntry {
    /// The prefix of the methods the core calls: `<handler>.create`, `<handler>.resolve`, ...
    pub handler: String,
    /// The ways a conversation with this plugin's folder may end (at most 5, ids unique), in
    /// the menu's order. Static, so the menu draws them at once; an action with a `safeTitle`
    /// is then shown with it once `<handler>.endPlan` answers `loses: false`. Empty: the plain
    /// **End**.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<EndAction>>")]
    pub end: Vec<EndAction>,
}

/// One way to end a conversation whose folder a filler made: the core calls
/// `<handler>.endPlan` and `<handler>.end` with its `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct EndAction {
    /// `[a-z][a-z0-9-]{0,31}`, unique in the entry's list.
    pub id: String,
    /// The menu item's words: one line, 1 to 40 characters.
    pub title: String,
    /// The item and the dialog's button are red: the action destroys work.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub danger: bool,
    /// A Lucide name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// The words shown instead of `title`, never in the danger tone, when the action's plan
    /// says it loses nothing (`loses: false`): "End and clean up" for a discard of a pushed
    /// branch. One line, 1 to 40 characters. Absent: `title` always.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub safe_title: Option<String>,
    /// A Lucide name drawn with `safeTitle`; absent: `icon`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub safe_icon: Option<String>,
    /// The shell runs it at once when chosen: no dialog, no plan shown, no options sent (Git's
    /// discard). A boolean; absent: false, and a dialog first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub immediate: bool,
}

/// `keys` of a command: one binding or a list in the manifest, always a list when served.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyList(pub Vec<String>);

impl Serialize for KeyList {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

impl<'de> Deserialize<'de> for KeyList {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Keys {
            One(String),
            Many(Vec<String>),
        }
        Ok(Self(match Keys::deserialize(d)? {
            Keys::One(k) => vec![k],
            Keys::Many(k) => k,
        }))
    }
}

#[path = "slot_checks.rs"]
mod checks;
pub(super) use checks::{
    check_bar, check_end_actions, check_fence_langs, check_match, check_menu_action,
    check_menu_places, check_opt_icon, check_place, check_scheme, check_scope, check_title,
    check_widget_props,
};
