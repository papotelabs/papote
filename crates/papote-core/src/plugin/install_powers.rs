//! What a new version of a plugin can do beyond its `permissions` that the version it replaces
//! could not ([`PowerChanges`], wiki: Plugin abuse review, finding 5): none of it is in the
//! grant, so an update that gains any of it is left for the person
//! ([`super::auto_update::left_for_the_person`]) and its review lists it.

use super::contribute::Contributions;
use super::manifest::{ConfirmReason, Manifest};
use super::power_ui::ui_claim_keys;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use ts_rs::TS;

/// What the new version can do beyond its `permissions` that the version it replaces could not
/// (wiki: Plugin abuse review, finding 5). None of it is in the grant, so a reload or an update
/// would put it in force unseen; an update that gains any of it is never applied by the
/// auto-update policy ([`super::auto_update::left_for_the_person`]), and the update's review
/// lists it. For a new install, or a replaced version whose manifest cannot be read, everything
/// it has counts as gained.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PowerChanges {
    /// Agent file globs (`agents`) it lists that the version replaced did not: agents it lends
    /// to the workspaces it is added to.
    pub agents_added: Vec<String>,
    /// Its `note`, the text it puts in every agent's instructions, is new or changed.
    pub note_changed: bool,
    /// Tools the version replaced marked in `confirm` that it no longer marks, or marks as a
    /// smaller size (large to medium): they asked on every call, or at a lower level, and may
    /// not now. A stricter mark asks more often and is not listed.
    pub confirm_removed: Vec<String>,
    /// Other plugins' slots (`contribute` keys of another plugin's id) it contributes to that
    /// the version replaced did not: its handlers then run in those plugins' calls.
    pub slots_added: Vec<String>,
    /// Settings the version replaced marked `sensitive` that it no longer marks: a value read
    /// from the settings file (a cloned repository's) then applies with no approval.
    pub sensitive_dropped: Vec<String>,
    /// Views (`<slot>:<id>`) marked `actsForPerson` that were not: what the plugin asks of the
    /// core while serving them acts for the person, under a `*.person` capability already
    /// granted.
    pub acting_views_added: Vec<String>,
    /// Link schemes (`shell.link`) it claims that the version replaced did not.
    pub links_added: Vec<String>,
    /// Fence languages (`shell.fence`) it draws that the version replaced did not.
    pub fence_langs_added: Vec<String>,
    /// Commands (`shell.command`, by id) whose keys fire while Papote is not in front
    /// (`global`) that did not.
    pub global_keys_added: Vec<String>,
    /// Claims on Papote's own interface the version replaced lacked (a power plugin's, but
    /// `frame:`): `page:<slot:id>` (a view run in the page), `replace:<target>`,
    /// `inject:<place>:<id>`, `style:<path>`, `hook:<name>:<access>` (a hook going from read
    /// to write gains `hook:<name>:write`) and `frame:<origin>`.
    #[serde(default)]
    pub ui_added: Vec<String>,
}

impl PowerChanges {
    /// What `candidate` gains beside `before` (`None`: everything it has).
    pub fn between(candidate: &Manifest, before: Option<&Manifest>) -> Self {
        let note_changed = match before {
            Some(b) => candidate.note != b.note,
            None => candidate.note.is_some(),
        };
        let confirm_removed = before
            .map(|b| {
                b.confirm
                    .iter()
                    .filter(|(tool, reason)| {
                        rank(candidate.confirm.get(*tool)) < rank(Some(*reason))
                    })
                    .map(|(tool, _)| tool.clone())
                    .collect()
            })
            .unwrap_or_default();
        let sensitive_dropped = before
            .map(|b| {
                (b.settings.iter())
                    .filter(|(key, s)| {
                        s.sensitive && candidate.settings.get(*key).is_some_and(|n| !n.sensitive)
                    })
                    .map(|(key, _)| key.clone())
                    .collect()
            })
            .unwrap_or_default();
        let (now, was) = (&candidate.contribute, before.map(|b| &b.contribute));
        Self {
            agents_added: gained(&candidate.agents, before.map(|b| b.agents.clone())),
            note_changed,
            confirm_removed,
            slots_added: gained(other_slots(now), was.map(other_slots)),
            sensitive_dropped,
            acting_views_added: gained(acting_views(now), was.map(acting_views)),
            links_added: gained(link_schemes(now), was.map(link_schemes)),
            fence_langs_added: gained(fence_langs(now), was.map(fence_langs)),
            global_keys_added: gained(global_commands(now), was.map(global_commands)),
            ui_added: gained(ui_claims(candidate), before.map(ui_claims)),
        }
    }

    /// Whether it gains nothing.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// How large a `confirm` mark is: none (small), medium, large. A mark is made from the tool's
/// size, medium being `changes-workspace` ([`Manifest::confirm`]).
fn rank(reason: Option<&ConfirmReason>) -> u8 {
    match reason {
        None => 0,
        Some(ConfirmReason::ChangesWorkspace) => 1,
        Some(_) => 2,
    }
}

/// The entries of `now` that `before` lacks, in `now`'s order, each once (`before` `None`:
/// all of them).
fn gained(
    now: impl IntoIterator<Item = impl Into<String>>,
    before: Option<Vec<String>>,
) -> Vec<String> {
    let before: BTreeSet<String> = before.unwrap_or_default().into_iter().collect();
    let mut seen = BTreeSet::new();
    now.into_iter()
        .map(Into::into)
        .filter(|e| !before.contains(e) && seen.insert(e.clone()))
        .collect()
}

fn other_slots(c: &Contributions) -> Vec<String> {
    c.other.keys().cloned().collect()
}

fn acting_views(c: &Contributions) -> Vec<String> {
    let tabs = (c.tabs.iter())
        .filter(|t| t.acts_for_person)
        .map(|t| format!("shell.tab:{}", t.id));
    let panes = (c.panes.iter())
        .filter(|p| p.acts_for_person)
        .map(|p| format!("shell.pane:{}", p.id));
    let viewers = (c.viewers.iter())
        .filter(|v| v.acts_for_person)
        .map(|v| format!("shell.viewer:{}", v.id));
    let status = (c.status.iter())
        .filter(|s| s.acts_for_person)
        .map(|s| format!("shell.status:{}", s.id));
    tabs.chain(panes).chain(viewers).chain(status).collect()
}

fn link_schemes(c: &Contributions) -> Vec<String> {
    c.links.iter().map(|l| l.scheme.clone()).collect()
}

fn fence_langs(c: &Contributions) -> Vec<String> {
    c.fences
        .iter()
        .flat_map(|f| f.langs.iter().cloned())
        .collect()
}

fn ui_claims(m: &Manifest) -> Vec<String> {
    ui_claim_keys(&m.contribute, m.ui.as_ref(), &m.frames)
}

fn global_commands(c: &Contributions) -> Vec<String> {
    (c.commands.iter())
        .filter(|k| k.global)
        .map(|k| k.id.clone())
        .collect()
}

#[cfg(test)]
#[path = "install_powers_tests.rs"]
mod tests;
