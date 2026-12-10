//! `places` on a `shell.tab` entry (wiki: Show links, Plugin tabs): the elements of the tab's view
//! a person asks about, which `papote.find_place` offers as `show:` links. The view marks each
//! with the `anchor` prop of its components; the shell draws it as
//! `data-anchor="<plugin>.<anchor>"`, so a plugin can only name places under its own id.

use super::contribute::TabEntry;
use super::names::PluginId;
use super::slot_route::{MAX_QUERY_KEYS, MAX_SEGMENTS, check_query, check_segment};
use crate::show_link::ANCHOR_MAX;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

/// Most places one tab declares.
pub const PLACES_MAX: usize = 32;
/// Longest anchor of a plugin's place, in characters (as the `anchor` prop).
pub const PLUGIN_ANCHOR_MAX: usize = 64;
/// Longest title of a place, in characters.
pub const PLACE_TITLE_MAX: usize = 80;
/// Longest description of a place, in characters.
pub const PLACE_DESCRIPTION_MAX: usize = 200;

/// One place of a tab's view. Read strictly: an unknown key refuses the manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct TabPlace {
    /// The name the view gives the element with the `anchor` prop: `[A-Za-z0-9_-]`, 1 to
    /// [`PLUGIN_ANCHOR_MAX`], unique among all the plugin's places.
    pub anchor: String,
    /// What the place is called: one line, at most [`PLACE_TITLE_MAX`] characters.
    pub title: String,
    /// What is in it, at most [`PLACE_DESCRIPTION_MAX`] characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
    /// The page of the tab to open first, as `navigate`'s `path` (`["history"]`); empty: the
    /// tab's root.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub path: Vec<String>,
    /// The plugin's query to open it with, as `navigate`'s `query`; never the shell's own keys.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(as = "Option<BTreeMap<String, String>>", optional)]
    pub query: BTreeMap<String, String>,
}

/// An anchor a plugin's view may give an element: `[A-Za-z0-9_-]`, 1 to [`PLUGIN_ANCHOR_MAX`]
/// characters (no `.`: the shell splits `<plugin>.<anchor>` at the first dot).
pub fn is_plugin_anchor(anchor: &str) -> bool {
    (1..=PLUGIN_ANCHOR_MAX).contains(&anchor.len())
        && anchor
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// The anchor the shell draws for `plugin`'s `anchor`, the one a `show:` link names.
pub fn shell_anchor(plugin: &str, anchor: &str) -> String {
    format!("{plugin}.{anchor}")
}

/// Checks one tab's `places`: at most [`PLACES_MAX`], each well formed.
pub(super) fn check_places(places: &[TabPlace]) -> Result<(), String> {
    if places.len() > PLACES_MAX {
        return Err(format!(
            "`places` lists {} places, at most {PLACES_MAX}",
            places.len()
        ));
    }
    for (i, place) in places.iter().enumerate() {
        check_place(place).map_err(|e| format!("places[{i}]: {e}"))?;
    }
    Ok(())
}

fn check_place(p: &TabPlace) -> Result<(), String> {
    if !is_plugin_anchor(&p.anchor) {
        return Err(format!(
            "`anchor` {:?} must be 1 to {PLUGIN_ANCHOR_MAX} letters, digits, '_' or '-'",
            p.anchor
        ));
    }
    if p.title.trim().is_empty() {
        return Err("`title` is empty".into());
    }
    if p.title.chars().count() > PLACE_TITLE_MAX || p.title.chars().any(char::is_control) {
        return Err(format!(
            "`title` must be one line of at most {PLACE_TITLE_MAX} characters"
        ));
    }
    if p.description
        .as_ref()
        .is_some_and(|d| d.chars().count() > PLACE_DESCRIPTION_MAX)
    {
        return Err(format!(
            "`description` is over {PLACE_DESCRIPTION_MAX} characters"
        ));
    }
    if p.path.len() > MAX_SEGMENTS {
        return Err(format!("`path` has more than {MAX_SEGMENTS} segments"));
    }
    p.path
        .iter()
        .try_for_each(|s| check_segment(s))
        .map_err(|e| format!("`path`: {e}"))?;
    if p.query.len() > MAX_QUERY_KEYS {
        return Err(format!("`query` has more than {MAX_QUERY_KEYS} keys"));
    }
    p.query
        .iter()
        .try_for_each(|(k, v)| check_query(k, v))
        .map_err(|e| format!("`query`: {e}"))
}

/// The anchors of every tab's places, unique across the plugin's tabs.
pub(super) fn check_unique_anchors(tabs: &[TabEntry]) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for place in tabs.iter().flat_map(|t| &t.places) {
        if !seen.insert(place.anchor.as_str()) {
            return Err(format!(
                "contribute[\"shell.tab\"]: the place anchor {:?} appears twice",
                place.anchor
            ));
        }
    }
    Ok(())
}

/// Every place's `<plugin>.<anchor>` fits a `show:` link's anchor ([`ANCHOR_MAX`]): a long
/// plugin id leaves less room for the anchor.
pub(super) fn check_marks_fit(plugin: &PluginId, tabs: &[TabEntry]) -> Result<(), String> {
    match tabs
        .iter()
        .flat_map(|t| &t.places)
        .find(|p| shell_anchor(plugin.as_str(), &p.anchor).len() > ANCHOR_MAX)
    {
        Some(p) => Err(format!(
            "contribute[\"shell.tab\"]: the place anchor {:?} is too long for this plugin id: \
             \"<plugin id>.<anchor>\" must be at most {ANCHOR_MAX} characters",
            p.anchor
        )),
        None => Ok(()),
    }
}

#[cfg(test)]
#[path = "tab_places_tests.rs"]
mod tests;
