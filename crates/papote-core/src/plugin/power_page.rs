//! The page views of a plugin (`"runtime": "page"`): which of its contributions run in
//! Papote's window, and the checks that only a power plugin has one, lent entries included.

use super::contribute::{Contributions, is_core_slot};
use super::power_ui::{ViewRuntime, check_runtime};
use serde_json::Value;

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
