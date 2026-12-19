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
//!
//! A lent panel acts for the person only by its own entry's `actsForPerson: true`, in the
//! lending plugin's manifest; the call goes to the lending plugin, whose grant the request's
//! family then checks (`terminal.person`, `run.person`, `browser.person`). The slot's owner
//! declares no such view, so it neither sets the flag nor gains from it.

use super::contribute::Contributions;
use super::names::RESERVED_IDS;
use serde::{Deserialize, Serialize};
use serde_json::Value;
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
            slot => self.lent_entry(slot, id),
        };
        found.ok_or_else(|| format!("the plugin declares no view {view}"))
    }

    /// The views marked `actsForPerson`, as `<slot>:<id>`: the plugin's own (tabs, panes,
    /// viewers, status items), then those it lends to other plugins' view slots. The reader
    /// refuses a manifest with any but without `permissions.host` `"browser.person"`,
    /// `"terminal.person"` or `"run.person"`, and an update gaining one is left for the person.
    pub fn acting_views(&self) -> Vec<String> {
        let tabs = (self.tabs.iter())
            .filter(|t| t.acts_for_person)
            .map(|t| format!("shell.tab:{}", t.id));
        let panes = (self.panes.iter())
            .filter(|p| p.acts_for_person)
            .map(|p| format!("shell.pane:{}", p.id));
        let viewers = (self.viewers.iter())
            .filter(|v| v.acts_for_person)
            .map(|v| format!("shell.viewer:{}", v.id));
        let status = (self.status.iter())
            .filter(|s| s.acts_for_person)
            .map(|s| format!("shell.status:{}", s.id));
        let lent = self.lent_lists().flat_map(|(slot, list)| {
            list.iter()
                .filter(|e| lent_view(e) && lent_acts(e))
                .filter_map(move |e| Some(format!("{slot}:{}", e.get("id")?.as_str()?)))
        });
        tabs.chain(panes)
            .chain(viewers)
            .chain(status)
            .chain(lent)
            .collect()
    }

    /// The first of [`Contributions::acting_views`]; `None` when no view acts for the person.
    pub fn first_acting_for_person(&self) -> Option<String> {
        self.acting_views().into_iter().next()
    }

    /// The entry lent to another plugin's `slot` (not a core slot kept unserved, such as
    /// `conversation.workingFolder`) with this `id` and a `view`: `Some(acts)`, `acts` being its
    /// own `actsForPerson: true`. The flag is the lending plugin's, read from its manifest and
    /// judged against its grant at each request; the slot's owner neither sets nor gains it.
    fn lent_entry(&self, slot: &str, id: &str) -> Option<bool> {
        self.lent_lists()
            .find(|(s, _)| *s == slot)?
            .1
            .iter()
            .find(|e| e.get("id").and_then(|v| v.as_str()) == Some(id) && lent_view(e))
            .map(lent_acts)
    }

    /// The lists lent to plugins' slots, core slots left out.
    fn lent_lists(&self) -> impl Iterator<Item = (&str, &Vec<Value>)> {
        self.other.iter().filter_map(|(slot, list)| {
            let core = slot
                .split_once('.')
                .is_some_and(|(owner, _)| RESERVED_IDS.contains(&owner));
            (!core).then_some((slot.as_str(), list))
        })
    }
}

/// A lent entry names a `view` (a string): only such an entry is a view of the plugin.
fn lent_view(entry: &Value) -> bool {
    entry.get("view").is_some_and(Value::is_string)
}

/// A lent entry is marked `actsForPerson: true`; anything else (absent, `false`) is not.
fn lent_acts(entry: &Value) -> bool {
    entry.get("actsForPerson") == Some(&Value::Bool(true))
}

#[cfg(test)]
#[path = "view_ref_tests.rs"]
mod tests;
