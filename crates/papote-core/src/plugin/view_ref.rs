//! Which of a plugin's views made a `plugin.call`, and whether it acts for the person (wiki:
//! Browser plugin, decision 16; Plugin manifest, `actsForPerson`).
//!
//! The shell names the view as `<slot>:<id>`, the slot id and the contribution's id as the
//! manifest writes them (`shell.tab:browser`, `conversation.card:wiki.page`, a lent panel's
//! `dashboard.panel:clock`). The core does not take the name on trust where it can check it:
//! the view must be one the plugin's manifest declares ([`Contributions::acts_for_person`]),
//! else the call is refused. What it cannot check is that the shell names the view that really
//! made the call: the shell is trusted (it holds the per-launch token), the view's worker is
//! not, and the worker never names its view (the shell fills it in from where it mounted it).

use super::contribute::Contributions;
use super::names::RESERVED_IDS;
use serde::{Deserialize, Serialize};
use std::fmt;

/// The longest view name accepted, slot and id together.
const MAX_VIEW_REF: usize = 200;

/// A view of a plugin, as `plugin.call` names it: `<slot>:<id>`. Parsing checks the shape only;
/// whether the plugin has such a view is [`Contributions::acts_for_person`]'s question.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ViewRef {
    slot: String,
    id: String,
}

impl ViewRef {
    /// Reads `<owner>.<name>:<id>`: a slot id with a `.`, a `:`, then a non-empty id; at most
    /// 200 characters, no whitespace or control characters.
    pub fn parse(text: &str) -> Result<Self, String> {
        let bad = || {
            format!(
                "view {text:?} must be `<slot>:<id>`, as the manifest writes them \
                 (`shell.tab:browser`)"
            )
        };
        if text.len() > MAX_VIEW_REF || text.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(bad());
        }
        let (slot, id) = text.split_once(':').ok_or_else(bad)?;
        let slot_ok = slot
            .split_once('.')
            .is_some_and(|(owner, name)| !owner.is_empty() && !name.is_empty());
        if !slot_ok || id.is_empty() || id.contains(':') {
            return Err(bad());
        }
        Ok(Self {
            slot: slot.to_owned(),
            id: id.to_owned(),
        })
    }

    /// The slot id (`shell.tab`).
    pub fn slot(&self) -> &str {
        &self.slot
    }

    /// The contribution's id in that slot (a card's `kind`).
    pub fn id(&self) -> &str {
        &self.id
    }
}

impl fmt::Display for ViewRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.slot, self.id)
    }
}

impl TryFrom<String> for ViewRef {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        Self::parse(&text)
    }
}

impl From<ViewRef> for String {
    fn from(view: ViewRef) -> Self {
        view.to_string()
    }
}

impl Contributions {
    /// Whether `view` acts for the person (`actsForPerson: true` on its entry), so what the
    /// plugin asks of the core while serving its call may act on the person's behalf (their
    /// browser page). `Err` when the manifest declares no such view: a status item without a
    /// `view`, an unknown id, a slot that holds no views.
    pub fn acts_for_person(&self, view: &ViewRef) -> Result<bool, String> {
        let id = view.id();
        let found = match view.slot() {
            "shell.tab" => self
                .tabs
                .iter()
                .find(|t| t.id == id)
                .map(|t| t.acts_for_person),
            "shell.pane" => self
                .panes
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.acts_for_person),
            "shell.viewer" => self
                .viewers
                .iter()
                .find(|v| v.id == id)
                .map(|v| v.acts_for_person),
            "shell.status" => self
                .status
                .iter()
                .find(|s| s.id == id && s.view.is_some())
                .map(|s| s.acts_for_person),
            "shell.widget" => self.widgets.iter().find(|w| w.id == id).map(|_| false),
            "conversation.card" => self.cards.iter().find(|c| c.kind == id).map(|_| false),
            slot => self.lent_entry(slot, id).then_some(false),
        };
        found.ok_or_else(|| format!("the plugin declares no view {view}"))
    }

    /// The first view marked `actsForPerson`, as `<slot>:<id>`; `None` when no view is. The
    /// reader refuses one without `permissions.host` `"browser.person"`, `"terminal.person"` or
    /// `"run.person"`.
    pub fn first_acting_for_person(&self) -> Option<String> {
        let tab = self.tabs.iter().find(|t| t.acts_for_person);
        let pane = self.panes.iter().find(|p| p.acts_for_person);
        let viewer = self.viewers.iter().find(|v| v.acts_for_person);
        let status = self.status.iter().find(|s| s.acts_for_person);
        tab.map(|t| format!("shell.tab:{}", t.id))
            .or_else(|| pane.map(|p| format!("shell.pane:{}", p.id)))
            .or_else(|| viewer.map(|v| format!("shell.viewer:{}", v.id)))
            .or_else(|| status.map(|s| format!("shell.status:{}", s.id)))
    }

    /// Whether an entry lent to another plugin's `slot` (not a core slot kept unserved, such as
    /// `conversation.workingFolder`) has this `id` and a `view`.
    fn lent_entry(&self, slot: &str, id: &str) -> bool {
        let core = slot
            .split_once('.')
            .is_some_and(|(owner, _)| RESERVED_IDS.contains(&owner));
        !core
            && self.other.get(slot).is_some_and(|list| {
                list.iter().any(|e| {
                    e.get("id").and_then(|v| v.as_str()) == Some(id)
                        && e.get("view").is_some_and(|v| v.is_string())
                })
            })
    }
}

#[cfg(test)]
#[path = "view_ref_tests.rs"]
mod tests;
