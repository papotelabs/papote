//! What a **power** plugin may do to Papote's own interface (wiki: Plugin sandbox › Power
//! plugins): a view run in Papote's window rather than in a worker ([`ViewRuntime::Page`]), the
//! manifest's top-level `ui` ([`UiSection`]: views it replaces or wraps, views it injects, style
//! sheets, hooks into the shell), and the features of the `ui-frame`s its views embed
//! ([`FrameEntry`], open to every plugin within limits).
//!
//! The reader refuses all of it but `frames` for a plugin without `"power": true`; the shell
//! draws it only for a plugin whose grant records `power`, and never in safe mode. What a new
//! version gains of it is a power change ([`super::install_powers::PowerChanges::ui_added`]),
//! never applied by an automatic update.

use super::contribute::{Contributions, is_core_slot};
use super::names::{check_entry_id, check_relative_path, check_view_path};
use super::permissions::check_origin;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

/// Where a view's module runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ViewRuntime {
    /// In a worker, drawing through the shell's remote components (the default).
    #[default]
    Worker,
    /// In Papote's window, with every web API: a power plugin's only.
    Page,
}

impl ViewRuntime {
    /// Whether it is the default, a worker: such an entry serializes without `runtime`.
    pub fn is_worker(&self) -> bool {
        *self == ViewRuntime::Worker
    }
}

/// `shadow`'s default: a page view is drawn in a shadow root of its own.
pub(super) fn yes() -> bool {
    true
}

/// Whether `shadow` is its default, so an entry serializes without it.
pub(super) fn is_true(value: &bool) -> bool {
    *value
}

/// A view entry's `runtime` and `shadow` together: `"shadow": false` only for a page view.
pub(super) fn check_runtime(runtime: ViewRuntime, shadow: bool) -> Result<(), String> {
    if !shadow && runtime != ViewRuntime::Page {
        return Err("\"shadow\" is for a \"runtime\": \"page\" view".into());
    }
    Ok(())
}

/// The view ids the shell wraps, each a target of `ui.replace`.
pub const UI_VIEW_IDS: [&str; 8] = [
    "shell.topbar",
    "shell.statusBar",
    "shell.home",
    "shell.settings",
    "workspace.view",
    "workspace.dock",
    "conversation.transcript",
    "conversation.composer",
];

/// The most entries `ui.replace` and `ui.inject` may each have.
pub const MAX_UI_ENTRIES: usize = 32;

/// The most files `ui.styles` may have.
pub const MAX_UI_STYLES: usize = 16;

/// How a `ui.replace` view takes its target's place.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum UiMode {
    /// The plugin's view is drawn instead of the shell's (the default).
    #[default]
    Replace,
    /// The plugin's view is drawn around the shell's, which it is handed (`ctx.original`).
    /// For a view id only: a component is replaced.
    Wrap,
}

/// One `ui.replace` entry: a view of the shell, or a component, the plugin draws instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct UiReplace {
    /// A view id of [`UI_VIEW_IDS`], or a component `ui-<name>`; unique in the list.
    pub target: String,
    /// The page module drawing it, relative to the plugin folder.
    pub view: String,
    /// Replace (the default) or wrap.
    #[serde(default)]
    pub mode: UiMode,
    /// Drawn in a shadow root of its own (the default); absent when true.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    #[ts(as = "Option<bool>", optional)]
    pub shadow: bool,
}

/// Where a `ui.inject` view is placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum UiPlace {
    /// The start of the top bar.
    #[serde(rename = "header.start")]
    HeaderStart,
    /// The end of the top bar.
    #[serde(rename = "header.end")]
    HeaderEnd,
    /// The left end of the status bar.
    #[serde(rename = "statusBar.left")]
    StatusBarLeft,
    /// The right end of the status bar.
    #[serde(rename = "statusBar.right")]
    StatusBarRight,
    /// The top of the dock or sidebar.
    #[serde(rename = "sidebar.top")]
    SidebarTop,
    /// The bottom of the dock or sidebar.
    #[serde(rename = "sidebar.bottom")]
    SidebarBottom,
    /// A layer over the whole window, letting events through where the view draws nothing.
    #[serde(rename = "overlay")]
    Overlay,
}

impl UiPlace {
    /// As `plugin.json` writes it (`header.end`).
    pub fn as_str(self) -> &'static str {
        match self {
            UiPlace::HeaderStart => "header.start",
            UiPlace::HeaderEnd => "header.end",
            UiPlace::StatusBarLeft => "statusBar.left",
            UiPlace::StatusBarRight => "statusBar.right",
            UiPlace::SidebarTop => "sidebar.top",
            UiPlace::SidebarBottom => "sidebar.bottom",
            UiPlace::Overlay => "overlay",
        }
    }
}

/// One `ui.inject` entry: a page view the shell places at `place`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct UiInject {
    /// Bare id, unique in the list.
    pub id: String,
    /// Where it is placed.
    pub place: UiPlace,
    /// The page module drawing it, relative to the plugin folder.
    pub view: String,
    /// Drawn in a shadow root of its own (the default); absent when true.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    #[ts(as = "Option<bool>", optional)]
    pub shadow: bool,
}

/// A part of the shell a plugin may follow (and, with `write`, drive) from its page code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum UiHook {
    /// The address: read it, follow it, go elsewhere.
    Navigation,
    /// The header tabs.
    Tabs,
    /// The current workspace's conversations.
    Conversations,
    /// The workspaces.
    Workspaces,
    /// The theme's mode and tokens.
    Theme,
    /// Palette commands and their keys.
    Commands,
}

impl UiHook {
    /// As `plugin.json` writes it (`navigation`).
    pub fn as_str(self) -> &'static str {
        match self {
            UiHook::Navigation => "navigation",
            UiHook::Tabs => "tabs",
            UiHook::Conversations => "conversations",
            UiHook::Workspaces => "workspaces",
            UiHook::Theme => "theme",
            UiHook::Commands => "commands",
        }
    }
}

/// What a hook allows: `write` includes `read`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum HookAccess {
    /// Follow it.
    Read,
    /// Follow it and drive it.
    Write,
}

impl HookAccess {
    /// As `plugin.json` writes it (`read`).
    pub fn as_str(self) -> &'static str {
        match self {
            HookAccess::Read => "read",
            HookAccess::Write => "write",
        }
    }
}

/// The manifest's top-level `ui`: how a power plugin changes Papote's own interface.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct UiSection {
    /// A page module started while the plugin's interface changes are on (`start(papote)`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub module: Option<String>,
    /// Views of the shell, or components, it draws instead; at most [`MAX_UI_ENTRIES`].
    #[serde(default)]
    pub replace: Vec<UiReplace>,
    /// Views it places in the shell; at most [`MAX_UI_ENTRIES`].
    #[serde(default)]
    pub inject: Vec<UiInject>,
    /// CSS files added to the window, after the app's own; at most [`MAX_UI_STYLES`].
    #[serde(default)]
    pub styles: Vec<String>,
    /// The parts of the shell its page code may follow or drive.
    #[serde(default)]
    pub hooks: BTreeMap<UiHook, HookAccess>,
}

impl UiSection {
    /// Every file it names: the module, the replacing and injected views, the style sheets.
    pub fn files(&self) -> BTreeSet<&str> {
        let mut out: BTreeSet<&str> = BTreeSet::new();
        out.extend(self.module.as_deref());
        out.extend(self.replace.iter().map(|r| r.view.as_str()));
        out.extend(self.inject.iter().map(|i| i.view.as_str()));
        out.extend(self.styles.iter().map(String::as_str));
        out
    }
}

/// What a plugin's views may let a `ui-frame` of `origin` use: a key of the manifest's `frames`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct FrameEntry {
    /// The permission policy features (`fullscreen`, `clipboard-write`) the frame may be
    /// allowed: those of [`FRAME_FEATURES`], and for a power plugin those of
    /// [`POWER_FRAME_FEATURES`] too.
    #[serde(default)]
    pub allow: Vec<String>,
}

/// The `ui-frame` features any plugin may allow.
pub const FRAME_FEATURES: [&str; 7] = [
    "fullscreen",
    "clipboard-read",
    "clipboard-write",
    "picture-in-picture",
    "autoplay",
    "encrypted-media",
    "web-share",
];

/// The `ui-frame` features only a power plugin may allow: they reach the person's devices,
/// where they are, or their screen.
pub const POWER_FRAME_FEATURES: [&str; 11] = [
    "camera",
    "microphone",
    "geolocation",
    "display-capture",
    "midi",
    "usb",
    "serial",
    "hid",
    "bluetooth",
    "screen-wake-lock",
    "xr-spatial-tracking",
];

/// What a plugin claims of Papote's interface, for the add card and the store page, each list
/// in manifest order. [`super::manifest::Manifest::ui_claims`] makes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UiClaims {
    /// Its views run in Papote's window, `<slot>:<id>` ([`Contributions::page_views`]).
    pub page_views: Vec<String>,
    /// What it replaces or wraps: `shell.statusBar (wrap)`, `ui-chart (replace)`.
    pub replaces: Vec<String>,
    /// Where it places views (`header.end`), each place once.
    pub injects: Vec<String>,
    /// Its style sheets, by path.
    pub styles: Vec<String>,
    /// What its page code may follow or drive: `navigation: write`.
    pub hooks: Vec<String>,
    /// The origins its views may frame, with the features of `frames`.
    pub frames: Vec<String>,
}

impl UiClaims {
    /// The claims of a manifest's contributions, `ui` and `frames`; `None` when it claims
    /// nothing.
    pub fn of(
        contribute: &Contributions,
        ui: Option<&UiSection>,
        frames: &BTreeMap<String, FrameEntry>,
    ) -> Option<Self> {
        let mut claims = Self {
            page_views: contribute.page_views(),
            frames: frames.keys().cloned().collect(),
            ..Self::default()
        };
        if let Some(ui) = ui {
            claims.replaces = (ui.replace.iter())
                .map(|r| {
                    let mode = match r.mode {
                        UiMode::Replace => "replace",
                        UiMode::Wrap => "wrap",
                    };
                    format!("{} ({mode})", r.target)
                })
                .collect();
            let mut places = BTreeSet::new();
            claims.injects = (ui.inject.iter())
                .map(|i| i.place.as_str().to_owned())
                .filter(|p| places.insert(p.clone()))
                .collect();
            claims.styles = ui.styles.clone();
            claims.hooks = (ui.hooks.iter())
                .map(|(hook, access)| format!("{}: {}", hook.as_str(), access.as_str()))
                .collect();
        }
        (claims != Self::default()).then_some(claims)
    }
}

/// The interface claims of a manifest as [`super::install_powers::PowerChanges::ui_added`] lists
/// them: `page:<slot:id>`, `replace:<target>`, `inject:<place>:<id>`, `style:<path>`,
/// `hook:<name>:<access>` and `frame:<origin>`, in that order. A hook is listed with every access
/// it gives (`read`, and `write` for a writer), so going from read to write gains one.
pub(super) fn ui_claim_keys(
    contribute: &Contributions,
    ui: Option<&UiSection>,
    frames: &BTreeMap<String, FrameEntry>,
) -> Vec<String> {
    let mut out: Vec<String> = (contribute.page_views().into_iter())
        .map(|v| format!("page:{v}"))
        .collect();
    if let Some(ui) = ui {
        out.extend(ui.replace.iter().map(|r| format!("replace:{}", r.target)));
        out.extend((ui.inject.iter()).map(|i| format!("inject:{}:{}", i.place.as_str(), i.id)));
        out.extend(ui.styles.iter().map(|s| format!("style:{s}")));
        for (hook, access) in &ui.hooks {
            out.push(format!("hook:{}:read", hook.as_str()));
            if *access == HookAccess::Write {
                out.push(format!("hook:{}:write", hook.as_str()));
            }
        }
    }
    out.extend(frames.keys().map(|o| format!("frame:{o}")));
    out
}

/// Checks `ui`: only a power plugin's, and each entry well formed. The message names the key.
pub(super) fn check_ui(ui: &UiSection, power: bool) -> Result<(), String> {
    if !power {
        return Err(
            "ui: changes Papote's own interface, so only a power plugin may have it: \
             add \"power\": true"
                .into(),
        );
    }
    if let Some(module) = &ui.module {
        check_view_path(module).map_err(|e| format!("ui.module: {e}"))?;
    }
    if ui.replace.len() > MAX_UI_ENTRIES {
        return Err(format!("ui.replace: at most {MAX_UI_ENTRIES} entries"));
    }
    let mut targets = BTreeSet::new();
    for (i, r) in ui.replace.iter().enumerate() {
        check_replace(r).map_err(|e| format!("ui.replace[{i}]: {e}"))?;
        if !targets.insert(r.target.as_str()) {
            return Err(format!("ui.replace: target {:?} appears twice", r.target));
        }
    }
    if ui.inject.len() > MAX_UI_ENTRIES {
        return Err(format!("ui.inject: at most {MAX_UI_ENTRIES} entries"));
    }
    let mut ids = BTreeSet::new();
    for (i, inject) in ui.inject.iter().enumerate() {
        check_entry_id(&inject.id)
            .and_then(|()| check_view_path(&inject.view))
            .map_err(|e| format!("ui.inject[{i}]: {e}"))?;
        if !ids.insert(inject.id.as_str()) {
            return Err(format!("ui.inject: {:?} appears twice", inject.id));
        }
    }
    if ui.styles.len() > MAX_UI_STYLES {
        return Err(format!("ui.styles: at most {MAX_UI_STYLES} files"));
    }
    for (i, style) in ui.styles.iter().enumerate() {
        check_style_path(style).map_err(|e| format!("ui.styles[{i}]: {e}"))?;
    }
    Ok(())
}

/// A style sheet: a relative path to a `.css` file.
pub fn check_style_path(path: &str) -> Result<(), String> {
    check_relative_path(path)?;
    if path.ends_with(".css") {
        Ok(())
    } else {
        Err(format!("style {path:?} must be a .css file"))
    }
}

/// One `ui.replace` entry: a known view id or a component, a view, and no wrapped component.
fn check_replace(r: &UiReplace) -> Result<(), String> {
    let component = is_component(&r.target);
    if !component && !UI_VIEW_IDS.contains(&r.target.as_str()) {
        return Err(format!(
            "target {:?} is neither a view id ({}) nor a component ui-<name>",
            r.target,
            UI_VIEW_IDS.join(", ")
        ));
    }
    if component && r.mode == UiMode::Wrap {
        return Err(format!(
            "component {:?} is replaced, never wrapped: drop \"mode\": \"wrap\"",
            r.target
        ));
    }
    check_view_path(&r.view)
}

/// Whether `target` names a component: `ui-` then lowercase letters, digits and `-`.
fn is_component(target: &str) -> bool {
    target.strip_prefix("ui-").is_some_and(|name| {
        !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    })
}

/// Checks `frames`: each key an origin, each feature known; for a plugin that is not a power
/// plugin, each origin granted by `permissions.embed` and only the features of
/// [`FRAME_FEATURES`].
pub(super) fn check_frames(
    frames: &BTreeMap<String, FrameEntry>,
    embed: &[String],
    power: bool,
) -> Result<(), String> {
    for (origin, entry) in frames {
        check_origin(origin).map_err(|_| {
            format!("frames: {origin:?} must be an origin like https://grafana.example.com")
        })?;
        if !power && !embed.iter().any(|e| embed_covers(e, origin)) {
            return Err(format!(
                "frames: {origin:?} is not granted by permissions.embed"
            ));
        }
        for feature in &entry.allow {
            let basic = FRAME_FEATURES.contains(&feature.as_str());
            if !basic && !POWER_FRAME_FEATURES.contains(&feature.as_str()) {
                return Err(format!(
                    "frames: {origin:?}: {feature:?} is not a known feature"
                ));
            }
            if !basic && !power {
                return Err(format!(
                    "frames: {origin:?}: {feature:?} needs a power plugin"
                ));
            }
        }
    }
    Ok(())
}

/// Whether the `permissions.embed` entry `entry` grants `origin`, as the shell matches them:
/// the same origin, or `entry` ending in `:*` and `origin` on the same scheme and host, with
/// any port or none.
pub fn embed_covers(entry: &str, origin: &str) -> bool {
    if entry == origin {
        return true;
    }
    let Some(base) = entry.strip_suffix(":*") else {
        return false;
    };
    match origin.strip_prefix(base) {
        Some("") => true,
        Some(rest) => rest
            .strip_prefix(':')
            .is_some_and(|port| port == "*" || port.parse::<u16>().is_ok()),
        None => false,
    }
}

/// Refuses a page view in the contributions of a plugin that is not a power plugin, naming the
/// first one.
pub(super) fn check_page_views(contribute: &Contributions, power: bool) -> Result<(), String> {
    match contribute.first_page_view() {
        Some((slot, i)) if !power => Err(format!(
            "contribute[{slot:?}][{i}]: \"runtime\": \"page\" runs in Papote's window with every \
             web API, so only a power plugin may have one: add \"power\": true"
        )),
        _ => Ok(()),
    }
}

/// The `runtime` and `shadow` of an entry lent to another plugin's slot, kept as JSON: each of
/// its type, `shadow: false` only for a page view, and `runtime` only with a `view`.
pub(super) fn check_lent_runtime(entry: &Value) -> Result<(), String> {
    let runtime = lent_runtime(entry)?;
    let shadow = match entry.get("shadow") {
        None => true,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err("`shadow` must be a boolean".into()),
    };
    if entry.get("runtime").is_some() && entry.get("view").is_none() {
        return Err("\"runtime\" is for an entry with a \"view\"".into());
    }
    check_runtime(runtime, shadow)
}

/// The `runtime` of a lent entry: absent is a worker; anything but `"worker"` or `"page"` is an
/// error.
pub(super) fn lent_runtime(entry: &Value) -> Result<ViewRuntime, String> {
    match entry.get("runtime") {
        None => Ok(ViewRuntime::Worker),
        Some(Value::String(s)) if s == "worker" => Ok(ViewRuntime::Worker),
        Some(Value::String(s)) if s == "page" => Ok(ViewRuntime::Page),
        Some(_) => Err("`runtime` must be \"worker\" or \"page\"".into()),
    }
}

/// The `shadow` of a lent entry as read: true unless it says `false`.
pub(super) fn lent_shadow(entry: &Value) -> bool {
    entry.get("shadow").and_then(Value::as_bool).unwrap_or(true)
}

impl Contributions {
    /// `<slot>:<id>` of every entry whose view runs in the page (`"runtime": "page"`): a card is
    /// named by its kind, an entry lent to another plugin's slot by its `id`, else its index.
    pub fn page_views(&self) -> Vec<String> {
        self.page_entries()
            .into_iter()
            .map(|(slot, name, _)| format!("{slot}:{name}"))
            .collect()
    }

    /// The slot and index of the first entry whose view runs in the page.
    pub fn first_page_view(&self) -> Option<(String, usize)> {
        self.page_entries()
            .into_iter()
            .next()
            .map(|(slot, _, i)| (slot, i))
    }

    /// Every page-runtime entry: its slot, its name and its index in the slot's list.
    fn page_entries(&self) -> Vec<(String, String, usize)> {
        fn typed<T>(
            out: &mut Vec<(String, String, usize)>,
            slot: &str,
            list: &[T],
            runtime: impl Fn(&T) -> ViewRuntime,
            name: impl Fn(&T) -> &str,
        ) {
            for (i, e) in list.iter().enumerate() {
                if runtime(e) == ViewRuntime::Page {
                    out.push((slot.to_owned(), name(e).to_owned(), i));
                }
            }
        }
        let mut out = Vec::new();
        typed(&mut out, "shell.tab", &self.tabs, |t| t.runtime, |t| &t.id);
        typed(
            &mut out,
            "shell.status",
            &self.status,
            |s| s.runtime,
            |s| &s.id,
        );
        typed(
            &mut out,
            "conversation.card",
            &self.cards,
            |c| c.runtime,
            |c| &c.kind,
        );
        typed(
            &mut out,
            "shell.pane",
            &self.panes,
            |p| p.runtime,
            |p| &p.id,
        );
        typed(
            &mut out,
            "shell.viewer",
            &self.viewers,
            |v| v.runtime,
            |v| &v.id,
        );
        typed(
            &mut out,
            "shell.widget",
            &self.widgets,
            |w| w.runtime,
            |w| &w.id,
        );
        let lent = self.other.iter().filter(|(slot, _)| !is_core_slot(slot));
        for (slot, list) in lent {
            for (i, e) in list.iter().enumerate() {
                if lent_runtime(e) == Ok(ViewRuntime::Page) {
                    let name = match e.get("id").and_then(Value::as_str) {
                        Some(id) => id.to_owned(),
                        None => i.to_string(),
                    };
                    out.push((slot.clone(), name, i));
                }
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "power_ui_tests.rs"]
mod tests;
