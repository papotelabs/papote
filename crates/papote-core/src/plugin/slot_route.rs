//! The route a `shell.command` or `shell.menu` handler may answer, so choosing it can open the
//! plugin's own tab even when that tab is not open yet (Files' Ctrl P, "Search in all files").
//!
//! The handler answers its usual result with an optional `route`: `{ tab, path?, query?,
//! pane? }`, the plugin's part of the address as a tab view's `navigate` writes it (wiki: URL
//! format, As built: a plugin's part of the address), and maybe which of the plugin's own
//! panes of that tab shows beside it. The core checks it against the same rules the shell
//! applies to `navigate`, but **refuses** what the shell would drop, and writes the address
//! `/w/<ws>/<tab>/<segments percent-encoded>?pane=<plugin>%3A<pane>&<query>` the shell follows.

use super::manifest::Manifest;
use super::names::{PluginId, is_bidi_control};
use crate::ids::WorkspaceSlug;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use ts_rs::TS;

/// Most path segments a route may hold (as `navigate`).
pub const MAX_SEGMENTS: usize = 64;
/// Longest path segment, in characters (as `navigate`).
pub const MAX_SEGMENT: usize = 1024;
/// Most query keys (as the address).
pub const MAX_QUERY_KEYS: usize = 20;
/// Longest query key, in characters.
pub const MAX_QUERY_KEY: usize = 64;
/// Longest query value, in characters.
pub const MAX_QUERY_VALUE: usize = 2048;
/// The shell's own query parameters, which a plugin's route never sets.
pub const SHELL_QUERY_KEYS: [&str; 8] = [
    "c", "pane", "rpane", "plugin", "palette", "preview", "ws", "q",
];

/// `route` in a command's or menu item's handler result: a place in one of the plugin's own
/// tabs. Read strictly: an unknown key refuses it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct HandlerRoute {
    /// The id of one of the plugin's own `shell.tab` entries.
    pub tab: String,
    /// The segments under the tab, decoded (`["src", "main.rs"]`); each may hold `/`, which
    /// the address encodes. Empty: the tab's root.
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub path: Vec<String>,
    /// The plugin's query (`{ "search": "foo" }`): string values, never the shell's own keys.
    #[serde(default)]
    #[ts(as = "Option<BTreeMap<String, String>>", optional)]
    pub query: BTreeMap<String, String>,
    /// The pane shown in the tab's left column: the bare id of one of the plugin's own
    /// `shell.pane` entries whose `bar` is `tab:<tab>`. The address names it as the shell
    /// does, `pane=<plugin>:<id>`; a plain `query` key `pane` stays refused. Absent: the
    /// address names no pane, and the shell shows the tab's first. A pane its `when` hides
    /// is not shown: the core cannot judge that here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pane: Option<String>,
}

/// The address a handler's `answer` asks the shell to follow: `None` when the answer is not
/// an object or its `route` is absent or `null`. A route that breaks a rule is `Err(why)`:
/// the shell must not guess what the plugin meant.
pub fn route_of(
    answer: &Value,
    workspace: &WorkspaceSlug,
    manifest: &Manifest,
) -> Result<Option<String>, String> {
    let Some(raw) = answer.get("route").filter(|r| !r.is_null()) else {
        return Ok(None);
    };
    let route: HandlerRoute =
        serde_json::from_value(raw.clone()).map_err(|e| format!("`route`: {e}"))?;
    check(&route, manifest)?;
    Ok(Some(address(&route, workspace, &manifest.id)))
}

/// The rules of `navigate`, plus: the tab is the plugin's own, and so is the pane, in that tab.
fn check(route: &HandlerRoute, manifest: &Manifest) -> Result<(), String> {
    if !manifest.contribute.tabs.iter().any(|t| t.id == route.tab) {
        return Err(format!(
            "tab {:?} is not one of the plugin's tabs",
            route.tab
        ));
    }
    if let Some(pane) = &route.pane {
        check_pane(pane, &route.tab, manifest)?;
    }
    if route.path.len() > MAX_SEGMENTS {
        return Err(format!("more than {MAX_SEGMENTS} path segments"));
    }
    route.path.iter().try_for_each(|s| check_segment(s))?;
    if route.query.len() > MAX_QUERY_KEYS {
        return Err(format!("more than {MAX_QUERY_KEYS} query keys"));
    }
    route
        .query
        .iter()
        .try_for_each(|(key, value)| check_query(key, value))
}

/// `pane` is one of the plugin's own panes and sits in `tab`'s left column: its `bar` is
/// `tab:<tab>`, compared as the shell lists a tab's panes (ids are lower case once read, so
/// the shell's lower-casing changes nothing). A pane of the right bar or of another tab is
/// refused: the address could not open it beside this tab.
fn check_pane(pane: &str, tab: &str, manifest: &Manifest) -> Result<(), String> {
    let Some(entry) = manifest.contribute.panes.iter().find(|p| p.id == pane) else {
        return Err(format!(
            "pane {pane:?} is not one of the plugin's panes (name its bare id, without the \
             plugin's)"
        ));
    };
    if entry.bar.strip_prefix("tab:") != Some(tab) {
        return Err(format!(
            "pane {pane:?} is on the bar {:?}, not in the tab {tab:?} (`bar`: \"tab:{tab}\")",
            entry.bar
        ));
    }
    Ok(())
}

/// A path segment: not empty, `.` or `..`, within [`MAX_SEGMENT`], and no control character.
/// Shared with a tab place's `path` ([`super::tab_places`]).
pub(crate) fn check_segment(segment: &str) -> Result<(), String> {
    if segment.is_empty() || segment == "." || segment == ".." {
        return Err(format!("path segment {segment:?} is empty, '.' or '..'"));
    }
    if segment.chars().count() > MAX_SEGMENT {
        return Err(format!("a path segment is over {MAX_SEGMENT} characters"));
    }
    if segment.chars().any(unsafe_char) {
        return Err(format!(
            "path segment {segment:?} holds a control character"
        ));
    }
    Ok(())
}

/// A query pair: a well-formed key not the shell's, and a value within [`MAX_QUERY_VALUE`]
/// with no control character. Shared with a tab place's `query` ([`super::tab_places`]).
pub(crate) fn check_query(key: &str, value: &str) -> Result<(), String> {
    check_key(key)?;
    if value.chars().count() > MAX_QUERY_VALUE {
        return Err(format!(
            "query {key:?} is over {MAX_QUERY_VALUE} characters"
        ));
    }
    if value.chars().any(unsafe_char) {
        return Err(format!("query {key:?} holds a control character"));
    }
    Ok(())
}

fn check_key(key: &str) -> Result<(), String> {
    let well_formed = !key.is_empty()
        && key.len() <= MAX_QUERY_KEY
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
    if !well_formed {
        return Err(format!(
            "query key {key:?} must be 1 to {MAX_QUERY_KEY} letters, digits, '_', '.' or '-'"
        ));
    }
    if SHELL_QUERY_KEYS.contains(&key) {
        return Err(format!("query key {key:?} is the shell's own"));
    }
    Ok(())
}

/// A control character or a bidi control, which the shell would take out of an address.
fn unsafe_char(c: char) -> bool {
    c.is_control() || is_bidi_control(c)
}

/// `/w/<ws>/<tab>/<segments>?<query>`, each piece encoded as `encodeURIComponent` does. A
/// route's `pane` comes first in the query, as the shell names a pane: `pane=<plugin>:<id>`,
/// `plugin` being the route's owner. Also the route of a plugin's place in `papote.find_place`
/// ([`crate::find_place_plugins`]).
pub(crate) fn address(
    route: &HandlerRoute,
    workspace: &WorkspaceSlug,
    plugin: &PluginId,
) -> String {
    let mut out = format!("/w/{workspace}/{}", route.tab);
    for segment in &route.path {
        out.push('/');
        encode(segment, &mut out);
    }
    let pane = route.pane.as_ref().map(|id| format!("{plugin}:{id}"));
    let pairs = pane
        .iter()
        .map(|key| ("pane", key.as_str()))
        .chain(route.query.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    for (i, (key, value)) in pairs.enumerate() {
        out.push(if i == 0 { '?' } else { '&' });
        encode(key, &mut out);
        out.push('=');
        encode(value, &mut out);
    }
    out
}

/// Percent-encodes every byte but `encodeURIComponent`'s unreserved ones.
fn encode(text: &str, out: &mut String) {
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(char::from(b));
        } else {
            // Writing to a String cannot fail.
            let _ = write!(out, "%{b:02X}");
        }
    }
}

#[cfg(test)]
#[path = "slot_route_tests.rs"]
mod tests;
