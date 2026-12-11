//! What a plugin lends to other plugins' slots, checked against the plugins Papote knows when
//! an agent's plugin is read (`papote.add_plugin_source`, `papote.reload_plugin_source`).
//!
//! The manifest reader keeps a lent slot as written ([`super::contribute`]): the contributor
//! cannot know its owner's offer, and lending to a plugin the person may install later is a
//! legitimate soft dependency. So a mistake (`dashboard.nope`, a panel without its `view`)
//! read as a success and showed only when the owner listed or called its slot. Here each lent
//! slot is judged as its owner would judge it ([`super::slot_view::read_view_entry`] for a view
//! slot, as `slot.list`; [`super::slot_plan`] for a data slot, as `slot.call`):
//! - its owner is found but does not offer the slot, or offers it as a menu: refused, naming
//!   what that owner offers;
//! - an entry its offer cannot use: refused with why, naming `contribute["<slot>"][<i>]`;
//! - no plugin found owns it: a warning naming the slots offered now, never a refusal.
//!
//! Pure: the engine hands in the plugins found ([`super::host_port::PluginHost::found`]).

use super::added::Found;
use super::manifest::Manifest;
use super::offer::{OfferEntry, SlotKind};
use super::slot_plan::{check_data_entry, check_judgeable};
use super::slot_view::read_view_entry;
use serde_json::Value;
use std::collections::BTreeSet;

/// Checks every slot `m` lends to against its owner among `found`; a slot of `m`'s own is
/// judged against `m` as now written, not the copy `found` may still hold. `Ok`: the warnings,
/// one per slot no plugin found owns. `Err`: the first fault, naming the field
/// (`contribute["dashboard.nope"]`).
pub fn check_lent_slots(m: &Manifest, found: &Found) -> Result<Vec<String>, String> {
    let mut warnings = Vec::new();
    for (slot, list) in &m.contribute.other {
        // The reader keeps only `<owner>.<name>` here (`check_kept_slot`).
        let Some((owner, name)) = slot.split_once('.') else {
            continue;
        };
        let owner_manifest = if owner == m.id.as_str() {
            Some(m)
        } else {
            found.get(owner)
        };
        let Some(owner_manifest) = owner_manifest else {
            warnings.push(no_owner(slot, owner, m, found));
            continue;
        };
        let Some(offer) = owner_manifest.offer.get(name) else {
            return Err(not_offered(slot, owner_manifest));
        };
        check_entries(slot, list, offer, m)?;
    }
    Ok(warnings)
}

/// Each entry of `list`, lent by `m` to `slot`, read against the owner's `offer`.
fn check_entries(
    slot: &str,
    list: &[Value],
    offer: &OfferEntry,
    m: &Manifest,
) -> Result<(), String> {
    let at = |i: usize, why: String| format!("contribute[{slot:?}][{i}]: {why}");
    if offer.kind == SlotKind::Menu {
        return Err(format!(
            "contribute[{slot:?}]: {slot} is a menu, filled by `shell.menu` entries whose \
             `place` is {slot:?}, not by `contribute[{slot:?}]`"
        ));
    }
    if offer.is_listed() {
        let mut seen = BTreeSet::new();
        for (i, raw) in list.iter().enumerate() {
            let entry = read_view_entry(raw, offer).map_err(|why| at(i, why))?;
            if let Some(when) = &entry.when {
                check_judgeable(when).map_err(|why| at(i, why))?;
            }
            if !seen.insert(entry.id.clone()) {
                return Err(at(i, format!("{:?} appears twice", entry.id)));
            }
        }
    } else if offer.is_callable() {
        for (i, raw) in list.iter().enumerate() {
            check_data_entry(raw, m).map_err(|why| at(i, why))?;
        }
    }
    Ok(())
}

/// The refusal of `slot`, which its owner (found) does not offer.
fn not_offered(slot: &str, owner: &Manifest) -> String {
    let (filled, menus) = offered_by(owner);
    let mut text = match filled.as_slice() {
        [] => format!(
            "contribute[{slot:?}]: the plugin {} offers no slot to fill",
            owner.id
        ),
        list => format!(
            "contribute[{slot:?}]: the plugin {} does not offer this slot; it offers {}",
            owner.id,
            list.join(", ")
        ),
    };
    if !menus.is_empty() {
        text.push_str(&format!(
            " (its menus {}, filled by `shell.menu` entries placed there)",
            menus.join(", ")
        ));
    }
    text
}

/// The warning for `slot`, whose `owner` no plugin found is: kept for a plugin installed later.
fn no_owner(slot: &str, owner: &str, m: &Manifest, found: &Found) -> String {
    let mut known: BTreeSet<String> = found
        .valid
        .iter()
        .filter(|p| p.id != m.id)
        .chain([m])
        .flat_map(|p| offered_by(p).0)
        .collect();
    known.retain(|s| s != slot);
    let known = match known.is_empty() {
        true => "none".to_owned(),
        false => known.into_iter().collect::<Vec<_>>().join(", "),
    };
    format!(
        "contribute[{slot:?}]: no plugin Papote knows offers this slot (no plugin {owner:?} is \
         found), so its entries do nothing unless such a plugin is installed later. Slots \
         offered now: {known}"
    )
}

/// The full ids of the slots `m` offers: those filled through `contribute`, then its menus.
fn offered_by(m: &Manifest) -> (Vec<String>, Vec<String>) {
    let full = |name: &String| format!("{}.{name}", m.id);
    let (menus, filled): (Vec<_>, Vec<_>) = m
        .offer
        .iter()
        .partition(|(_, offer)| offer.kind == SlotKind::Menu);
    (
        filled.into_iter().map(|(n, _)| full(n)).collect(),
        menus.into_iter().map(|(n, _)| full(n)).collect(),
    )
}

/// The refusal of `papote.add_plugin_source` when a slot its `plugin.json` lends to does not
/// fit ([`check_lent_slots`]).
pub fn refused_on_add(fault: &str) -> String {
    format!("plugin.json lends to a slot wrongly: {fault}. Fix it, then call this again.")
}

/// The refusal of `papote.reload_plugin_source` of the source `id` when a slot its
/// `plugin.json` lends to does not fit: nothing was read, the plugin runs as it was.
pub fn refused_on_reload(id: &str, fault: &str) -> String {
    format!(
        "The source {id} was not read again: plugin.json lends to a slot wrongly: {fault}. Fix \
         it, then call this again; until then the plugin runs as it was."
    )
}

/// Adds the warnings of [`check_lent_slots`] to a tool's result `text`, one line each.
pub fn push_warnings(text: &mut String, warnings: &[String]) {
    for w in warnings {
        text.push_str("\nWarning: ");
        text.push_str(w);
    }
}

#[cfg(test)]
#[path = "lent_slots_tests.rs"]
mod tests;
