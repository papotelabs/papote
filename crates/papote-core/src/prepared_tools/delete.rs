//! What the gate's card and the result of `papote.delete_prepared` say: each id by its title,
//! and which of the two happens (an own preset goes for good; the person's change of a
//! plugin's goes and the plugin's preset is back). An id with nothing set is said to be so,
//! never claimed deleted. The card stands for the rows it names ([`delete_plan`]): an own id
//! is given again once the highest is deleted, so a confirmed delete is checked against the
//! preset the card showed.

use super::describe::one_line;
use crate::card_text::{cut, markdown_text};
use crate::confirm::{ACTION_MAX, DETAILS_MAX};
use crate::presets::merge::PresetList;
use crate::presets::{PresetChange, PresetId};
use std::collections::BTreeMap;

/// The error of a call whose card could not name every preset it deletes.
pub const TOO_LONG: &str = "invalid params: the presets of this call are too many for the \
card the person would read at this level: delete fewer in one call";

/// What deleting one id does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deletion {
    /// A preset of the person's own: it goes for good.
    Own,
    /// The person's change of a plugin's preset: it goes, the plugin's preset is back.
    Plugin,
    /// The person's change of a preset no plugin ships now: it goes for good.
    Gone,
    /// Nothing is set for it: nothing goes.
    Nothing,
}

/// One id of a `papote.delete_prepared` call: what goes, and its title (one line) when the
/// list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteRow {
    /// The preset.
    pub id: PresetId,
    /// Its title, one line; `None` when the list does not show it.
    pub title: Option<String>,
    /// What goes.
    pub what: Deletion,
    /// The stored row that goes, as JSON (its prompt included); empty when nothing is set.
    /// Never on the card: what binds the card to the row it named.
    pub stored: String,
}

/// What deleting each of `ids` does, over the rows `saved` and the merged `list`.
pub fn deletions(
    ids: &[PresetId],
    saved: &BTreeMap<PresetId, PresetChange>,
    list: &PresetList,
) -> Vec<DeleteRow> {
    ids.iter()
        .map(|id| {
            let shown = list.presets.iter().find(|p| &p.id == id);
            let row = saved.get(id);
            let what = match (row, shown) {
                (None, _) => Deletion::Nothing,
                (Some(_), _) if id.own_number().is_some() => Deletion::Own,
                (Some(_), Some(_)) => Deletion::Plugin,
                (Some(_), None) => Deletion::Gone,
            };
            DeleteRow {
                id: id.clone(),
                title: shown.map(|p| one_line(&p.title)),
                what,
                stored: row
                    .map(|c| serde_json::json!(c).to_string())
                    .unwrap_or_default(),
            }
        })
        .collect()
}

/// The plan a delete card stands for: each row by id, with its title, what goes and the row
/// stored, as `(section, line)` pairs for the engine's reconfirmation.
pub fn delete_plan(rows: &[DeleteRow]) -> Vec<(String, String)> {
    rows.iter()
        .map(|r| {
            let line = format!("{:?} {:?} {}", r.what, r.title, r.stored);
            (r.id.to_string(), line)
        })
        .collect()
}

/// The gate card's action and details of a `papote.delete_prepared` call; [`TOO_LONG`] when
/// the details would not fit the card whole.
pub fn delete_text(rows: &[DeleteRow]) -> Result<(String, String), String> {
    let action = match rows {
        [one] => match &one.title {
            Some(t) => cut(
                &format!("Delete the prepared conversation “{t}”"),
                ACTION_MAX,
            ),
            None => format!("Delete the prepared conversation {}", one.id),
        },
        _ => format!("Delete {} prepared conversations", rows.len()),
    };
    let mut details = String::new();
    for row in rows {
        let what = match row.what {
            Deletion::Own => "the person's own preset goes for good.",
            Deletion::Plugin => {
                "the person's changes go (hidden and order included); the plugin's preset is back."
            }
            Deletion::Gone => "the person's change of a preset no plugin ships now goes for good.",
            Deletion::Nothing => "nothing is set for it: nothing goes.",
        };
        let named = match &row.title {
            Some(t) => format!("{} “{}”", row.id, markdown_text(t)),
            None => row.id.to_string(),
        };
        details.push_str(&format!("- {named}: {what}\n"));
    }
    details.push_str("\nNo tool brings a deleted preset back.");
    if details.chars().count() > DETAILS_MAX {
        return Err(TOO_LONG.to_owned());
    }
    Ok((action, details))
}

/// The result of an applied `papote.delete_prepared` call: what went, and the ids with
/// nothing set, never claimed deleted.
pub fn delete_result(rows: &[DeleteRow]) -> String {
    let list = |what: Deletion| {
        rows.iter()
            .filter(|r| r.what == what)
            .map(|r| match &r.title {
                Some(t) => format!("{} “{t}”", r.id),
                None => r.id.to_string(),
            })
            .collect::<Vec<_>>()
    };
    let mut parts = Vec::new();
    for (label, what) in [
        ("Deleted for good", Deletion::Own),
        (
            "The person's changes removed, the plugin's preset is back",
            Deletion::Plugin,
        ),
        (
            "Removed the change of a preset no plugin ships now",
            Deletion::Gone,
        ),
        ("Nothing was set, so nothing was deleted", Deletion::Nothing),
    ] {
        let names = list(what);
        if !names.is_empty() {
            parts.push(format!("{label}: {}.", names.join(", ")));
        }
    }
    parts.join(" ")
}
