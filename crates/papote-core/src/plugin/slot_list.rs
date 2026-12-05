//! `slot.list` and `slot.changed`: the owner of a **view** slot learns who fills it (wiki:
//! Dashboard plugin, How the dashboard learns the list; gap D2).
//!
//! A view slot has nothing to call: the shell runs each contributor's view in its own worker
//! inside the owner's view. What the owner needs is the list, to offer it (the Dashboard's
//! chooser) and to say why a saved panel is missing. So the owner's process sends the request
//! `slot.list` `{ slot }`, answered for the slot's **owner only**, as `slot.call` is, with one
//! answer covering every plugin added to the workspace ([`list`]): what is offered, and enough
//! to name each plugin and to say why a saved contribution is not (not added, failed, its
//! `when` false, broken, no longer lent). When that list may have
//! changed (a plugin added or removed, one that fails or recovers, a contributor's settings
//! changed, which `when.setting` reads) the host sends the owner's running process the
//! notification `slot.changed` `{ slot }` ([`SLOT_CHANGED`]), and the owner asks again.
//!
//! Pure: the host hands in the plugins added, their settings, a way to ask whether a
//! workspace path exists, and which of them failed.

use super::manifest::Manifest;
use super::names::PluginId;
use super::offer::OfferEntry;
use super::slot_call::{SlotCallRefusal, owned_offer};
use super::slot_plan::{Contributor, judge};
use super::slot_view::read_view_entry;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use ts_rs::TS;

/// The request a plugin sends the core.
pub const SLOT_LIST: &str = "slot.list";
/// The notification the core sends the owner of a view slot: ask `slot.list` again.
pub const SLOT_CHANGED: &str = "slot.changed";

/// `slot.list`'s params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct SlotListParams {
    /// The slot's full id, `<owner id>.<name>`; the owner must be the caller.
    pub slot: String,
}

/// `slot.changed`'s params: the slot whose list may have changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlotChangedParams {
    /// The slot's full id.
    pub slot: String,
}

/// One contribution offered now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlotContribution {
    /// The contributor. With `id` it names the contribution, `<plugin>.<id>`, the `ui-slot`'s
    /// `contribution`.
    pub plugin: PluginId,
    /// Bare id, unique in the plugin's list for the slot.
    pub id: String,
    /// Its name, as written; the owner falls back on the id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// Lucide name or the contributor's `.svg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// Its view module, as the shell serves it in the contributor's `slotViews`.
    pub view: String,
    /// Its `priority`, 0 when absent: the list is in that order, higher first.
    pub priority: i32,
    /// The fields of the offer's `entry` it carries, each of its declared type (the
    /// Dashboard's `description`, `width`, `height`); an absent one is not here.
    #[ts(type = "Record<string, unknown>")]
    pub entry: Map<String, Value>,
}

/// Why an added plugin's contributions are not offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SlotUnavailableReason {
    /// Its backend failed to start or crashed: `message` says why.
    Failed,
}

/// An added plugin with contributions to the slot that are not offered now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlotUnavailable {
    /// The contributor.
    pub plugin: PluginId,
    /// Why.
    pub reason: SlotUnavailableReason,
    /// The plugin's own error, for the owner to show.
    pub message: String,
}

/// A plugin, as the owner names it to the person: one added to the workspace (`plugins`) or one
/// the core knows that is not (`notAdded`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlotPlugin {
    /// Its id, as `contributions`, `withheld`, `unavailable` and `errors` name it.
    pub id: PluginId,
    /// Its display name, the manifest's `name` ("Runner"), for the chooser's groups and a
    /// saved panel's state ("The Runner plugin did not load").
    pub name: String,
}

/// Why a well-formed contribution of a plugin that has not failed is not offered now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SlotWithheldReason {
    /// Its `when` is false (a setting, the workspace's folder). `off`, the person's toggle,
    /// waits for the contribution toggles, which are not built.
    When,
}

/// A contribution not offered now though its plugin is added, has not failed and still lends
/// it: what lets the owner tell a panel switched off from one no longer offered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlotWithheld {
    /// The contributor.
    pub plugin: PluginId,
    /// The entry's bare id.
    pub id: String,
    /// Why.
    pub reason: SlotWithheldReason,
}

/// A contribution the core cannot use, named so its author can fix it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlotEntryError {
    /// The contributor.
    pub plugin: PluginId,
    /// Its `id`, or `#<index>` of an entry without one.
    pub contribution: String,
    /// Why.
    pub message: String,
}

/// `slot.list`'s answer: one for every plugin, so the owner has a single loading state.
///
/// A saved `<plugin>.<id>` is, in this order: not added (`plugin` not in `plugins`; named by
/// `notAdded` when the core knows it), failed
/// (in `unavailable`), offered (in `contributions`), withheld (in `withheld`), broken (in
/// `errors`), else no longer offered by its plugin.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlotListAnswer {
    /// Offered now: of the plugins added to the workspace that have not failed, the entries
    /// whose `when` holds; by `priority`, higher first, then the order the plugins were
    /// added, then their manifests'. The owner's own entries are listed too.
    pub contributions: Vec<SlotContribution>,
    /// Added plugins that contribute to the slot but are not offered now, with why, in the
    /// order added.
    pub unavailable: Vec<SlotUnavailable>,
    /// Entries left out because the core cannot use them.
    pub errors: Vec<SlotEntryError>,
    /// Every plugin added to the workspace, the owner included, in the order added, whether
    /// it lends to the slot or not: their names, and which are added at all.
    #[serde(default)]
    pub plugins: Vec<SlotPlugin>,
    /// Well-formed entries of plugins that have not failed, not offered now, with why; in
    /// the order added, then the manifests'.
    #[serde(default)]
    pub withheld: Vec<SlotWithheld>,
    /// The plugins the core knows (found in its plugin folders, with a manifest that reads)
    /// that are **not** added to the workspace, in the order found: only so a saved
    /// contribution of a plugin since removed is named ("The Runner plugin is not added")
    /// rather than shown by its bare id. Never a sign of being added: `plugins` alone says
    /// that. A plugin the core does not know (deleted from disk) is in neither.
    #[serde(default)]
    pub not_added: Vec<SlotPlugin>,
}

/// Names in `answer.not_added` each plugin of `found` (the valid plugins the core knows, in the
/// order found) that `answer.plugins` does not name, i.e. not added to the workspace.
pub fn name_not_added<'a>(
    answer: &mut SlotListAnswer,
    found: impl IntoIterator<Item = &'a Manifest>,
) {
    for m in found {
        if !answer.plugins.iter().any(|p| p.id == m.id) {
            answer.not_added.push(SlotPlugin {
                id: m.id.clone(),
                name: m.name.clone(),
            });
        }
    }
}

/// A plugin added to the workspace, as `slot.list` judges it.
pub struct Listed<'a> {
    /// Its manifest, settings and folder facts, as for `slot.call`.
    pub contributor: Contributor<'a>,
    /// Its error when its backend has failed; `None` otherwise (idle, running, no backend).
    pub failure: Option<&'a str>,
}

/// Answers `caller`'s `slot.list`, `added` being the plugins added to the workspace, in the
/// order added. Refused whole when the params are not `{ slot }`, the caller does not own the
/// slot, does not offer it, or it is not a `view` slot.
pub fn list(
    caller: &Manifest,
    params: Value,
    added: &[Listed<'_>],
) -> Result<SlotListAnswer, SlotCallRefusal> {
    let params: SlotListParams = serde_json::from_value(params)
        .map_err(|e| SlotCallRefusal::Invalid(format!("slot.list: {e}")))?;
    let offer = owned_offer(caller, &params.slot)?;
    if !offer.is_listed() {
        return Err(SlotCallRefusal::NotView(params.slot));
    }
    let mut answer = SlotListAnswer::default();
    for listed in added {
        add_contributor(&mut answer, listed, &params.slot, offer);
    }
    // Stable: ties keep the order added, then the manifest's.
    answer
        .contributions
        .sort_by_key(|c| std::cmp::Reverse(c.priority));
    Ok(answer)
}

/// Adds `listed` to `answer`: the plugin, and its entries to `slot`, or that they are
/// unavailable when its backend has failed.
fn add_contributor(
    answer: &mut SlotListAnswer,
    listed: &Listed<'_>,
    slot: &str,
    offer: &OfferEntry,
) {
    let c = &listed.contributor;
    let plugin = &c.manifest.id;
    answer.plugins.push(SlotPlugin {
        id: plugin.clone(),
        name: c.manifest.name.clone(),
    });
    let Some(list) = c
        .manifest
        .contribute
        .other
        .get(slot)
        .filter(|l| !l.is_empty())
    else {
        return;
    };
    if let Some(why) = listed.failure {
        answer.unavailable.push(SlotUnavailable {
            plugin: plugin.clone(),
            reason: SlotUnavailableReason::Failed,
            message: why.to_owned(),
        });
        return;
    }
    let mut seen = BTreeSet::new();
    for (i, raw) in list.iter().enumerate() {
        add_entry(answer, c, (i, raw), offer, &mut seen);
    }
}

/// Adds entry `i` of `c` to `answer`: listed, withheld by its `when`, or left out with
/// the reason (it does not read, its id was seen, its `when` cannot be judged).
fn add_entry(
    answer: &mut SlotListAnswer,
    c: &Contributor<'_>,
    (i, raw): (usize, &Value),
    offer: &OfferEntry,
    seen: &mut BTreeSet<String>,
) {
    let plugin = &c.manifest.id;
    let left_out = |message: String| SlotEntryError {
        plugin: plugin.clone(),
        contribution: raw
            .get("id")
            .and_then(Value::as_str)
            .map_or_else(|| format!("#{i}"), str::to_owned),
        message,
    };
    let entry = match read_view_entry(raw, offer) {
        Ok(e) => e,
        Err(why) => {
            answer.errors.push(left_out(why));
            return;
        }
    };
    if !seen.insert(entry.id.clone()) {
        let twice = format!("{:?} appears twice", entry.id);
        answer.errors.push(left_out(twice));
        return;
    }
    match entry.when.as_ref().map_or(Ok(true), |w| judge(w, c)) {
        Err(why) => answer.errors.push(left_out(why)),
        Ok(false) => answer.withheld.push(SlotWithheld {
            plugin: plugin.clone(),
            id: entry.id,
            reason: SlotWithheldReason::When,
        }),
        Ok(true) => answer.contributions.push(SlotContribution {
            plugin: plugin.clone(),
            id: entry.id,
            title: entry.title,
            icon: entry.icon,
            view: entry.view,
            priority: entry.priority,
            entry: entry.entry,
        }),
    }
}

/// The view slots `owner` offers that `contributor`'s manifest fills, by full id: the slots
/// whose owner gets `slot.changed` when `contributor` changes. A contributor with no entries
/// for any of them changes none of their lists.
pub fn filled_by(owner: &Manifest, contributor: &Manifest) -> Vec<String> {
    owner
        .offer
        .iter()
        .filter(|(_, offer)| offer.is_listed())
        .map(|(name, _)| format!("{}.{name}", owner.id))
        .filter(|slot| {
            contributor
                .contribute
                .other
                .get(slot)
                .is_some_and(|l| !l.is_empty())
        })
        .collect()
}

#[cfg(test)]
#[path = "slot_list_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "slot_list_names_tests.rs"]
mod names_tests;
