//! Contributions to a plugin's **view** slot (wiki: Dashboard plugin, Lending a panel): a view
//! the contributor lends, run in its own worker inside the owner's view (`ui-slot`).
//!
//! The contributor's manifest keeps such entries as written ([`super::contribute`]), since it
//! cannot know the owner's offer; they are read here, leniently, against that offer. Two uses:
//! - [`slot_views`]: what each plugin's view on `workspace/<slug>/plugins` serves the shell, so
//!   a `ui-slot` naming `<plugin>.<id>` finds the module to run;
//! - [`read_view_entry`]: what `slot.list` gives the owner ([`super::slot_list`]).

use super::added::Found;
use super::manifest::Manifest;
use super::names::{check_entry_id, check_icon, check_view_path};
use super::offer::OfferEntry;
use super::power_ui::{ViewRuntime, is_true, lent_runtime, lent_shadow, yes};
use super::slots::PropType;
use super::when::When;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

/// One view a plugin lends to another plugin's view slot, as its view on the plugins topic
/// serves it: the shell runs `view` when the owner's view places
/// `<ui-slot slot="<slot>" contribution="<plugin>.<id>">`.
///
/// A `shell.widget` entry is served too, with its `props` declaration (the core's own slot: no
/// owner offer to check). Otherwise: served only for a slot that a plugin found offers as a
/// `view` slot, and only for an entry
/// with a valid `id` and `view`, its `id` the first of that name in the slot's list; whether
/// it is offered now (its `when`, its plugin failed) is `slot.list`'s answer to the owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlotViewEntry {
    /// The slot's full id, `<owner id>.<name>` (`dashboard.panel`).
    pub slot: String,
    /// Bare id, unique in the plugin's list for that slot; outside it is `<plugin>.<id>`.
    pub id: String,
    /// Its name, as written; the owner shows the title `slot.list` gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// Lucide name or the plugin's `.svg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// The view module, relative to the plugin folder.
    pub view: String,
    /// The props the placing view passes (`shell.widget` only: its declaration, `{}` when it
    /// takes none); absent for a lent panel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub props: Option<BTreeMap<String, PropType>>,
    /// Where the view runs: a worker (absent) or, for a power plugin, the page.
    #[serde(default, skip_serializing_if = "ViewRuntime::is_worker")]
    #[ts(as = "Option<ViewRuntime>", optional)]
    pub runtime: ViewRuntime,
    /// A page view is drawn in a shadow root of its own unless this is `false`; absent when true.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    #[ts(as = "Option<bool>", optional)]
    pub shadow: bool,
}

/// An entry of a view slot, as read here.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewContribution {
    /// Bare id.
    pub id: String,
    /// Non-empty when present.
    pub title: Option<String>,
    /// A valid icon when present.
    pub icon: Option<String>,
    /// A valid view path.
    pub view: String,
    /// Higher first; 0 when absent.
    pub priority: i32,
    /// When it is offered.
    pub when: Option<When>,
    /// The offer's `entry` fields it carries, each of its type; others are dropped.
    pub entry: Map<String, Value>,
}

/// Reads one entry `raw` of a view slot against the owner's `offer`. An entry the core cannot
/// use is an error naming why: no `id` or `view`, a field of the wrong type, a `when` that
/// cannot be read. Fields the offer does not declare are dropped, not refused: the owner's
/// offer may have lost one since the contributor was written.
pub fn read_view_entry(raw: &Value, offer: &OfferEntry) -> Result<ViewContribution, String> {
    let text = |key: &str| -> Result<Option<String>, String> {
        match raw.get(key) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(format!("`{key}` must be a string")),
        }
    };
    let id = text("id")?.ok_or("has no `id`")?;
    check_entry_id(&id)?;
    let view = text("view")?.ok_or("has no `view`: a view slot runs one")?;
    check_view_path(&view)?;
    let title = text("title")?;
    if title.as_deref().is_some_and(|t| t.trim().is_empty()) {
        return Err("`title` is empty".into());
    }
    let icon = text("icon")?;
    icon.as_deref().map_or(Ok(()), check_icon)?;
    let priority = match raw.get("priority") {
        None => 0,
        Some(p) => p
            .as_i64()
            .and_then(|p| i32::try_from(p).ok())
            .ok_or("`priority` must be an integer")?,
    };
    let mut entry = Map::new();
    for (field, ty) in &offer.entry {
        if let Some(v) = raw.get(field) {
            if !ty.holds(v) {
                return Err(format!("{field:?} must be {}", ty.describe()));
            }
            entry.insert(field.clone(), v.clone());
        }
    }
    Ok(ViewContribution {
        id,
        title,
        icon,
        view,
        priority,
        when: super::slot_plan::read_when(raw)?,
        entry,
    })
}

/// The views `m` offers to be placed: its `shell.widget` entries first, then those it lends to
/// view slots of the plugins `found`, slot by slot, each list in manifest order. An entry that
/// cannot be read, or repeats an id, is left out here (the owner's `slot.list` names it).
pub fn slot_views(m: &Manifest, found: &Found) -> Vec<SlotViewEntry> {
    let mut out: Vec<SlotViewEntry> = m
        .contribute
        .widgets
        .iter()
        .map(|w| SlotViewEntry {
            slot: "shell.widget".to_owned(),
            id: w.id.clone(),
            title: w.title.clone(),
            icon: w.icon.clone(),
            view: w.view.clone(),
            props: Some(w.props.clone()),
            runtime: w.runtime,
            shadow: w.shadow,
        })
        .collect();
    for (slot, list) in &m.contribute.other {
        let Some(offer) = offer_of(slot, found).filter(|o| o.is_listed()) else {
            continue;
        };
        let mut seen = BTreeSet::new();
        for raw in list {
            let Ok(c) = read_view_entry(raw, offer) else {
                continue;
            };
            if seen.insert(c.id.clone()) {
                out.push(SlotViewEntry {
                    slot: slot.clone(),
                    id: c.id,
                    title: c.title,
                    icon: c.icon,
                    view: c.view,
                    props: None,
                    // Checked when the manifest was read (`check_kept_slot`).
                    runtime: lent_runtime(raw).unwrap_or_default(),
                    shadow: lent_shadow(raw),
                });
            }
        }
    }
    out
}

/// The offer behind a full slot id, `<owner>.<name>`, among the plugins `found`.
fn offer_of<'f>(slot: &str, found: &'f Found) -> Option<&'f OfferEntry> {
    let (owner, name) = slot.split_once('.')?;
    found.get(owner)?.offer.get(name)
}

#[cfg(test)]
#[path = "slot_view_tests.rs"]
mod tests;
