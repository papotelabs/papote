//! Which contributors a `slot.call` reaches, and in what order (wiki: Plugin runtime, Calling
//! the contributors of a slot). Pure: the host hands in the plugins added to the workspace,
//! their settings and a way to ask whether a workspace path exists.
//!
//! A contribution to another plugin's slot is kept as written by the manifest reader (the
//! contributor cannot know the owner's offer), so it is read here, leniently: an entry this
//! call cannot use is not an error of the call but one of the answer's `errors`, naming it.

use super::manifest::Manifest;
use super::names::{PluginId, check_handler};
use super::offer::{OfferEntry, SlotKind};
use super::when::When;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// A plugin added to the workspace, as a `slot.call` judges its contributions.
pub struct Contributor<'a> {
    /// Its manifest.
    pub manifest: &'a Manifest,
    /// Its resolved settings, for `when.setting`.
    pub settings: &'a Map<String, Value>,
    /// Whether a path relative to the workspace folder exists (a trailing `/` asks for a
    /// folder), for `when.workspaceHas`; false without a folder.
    pub workspace_has: &'a (dyn Fn(&str) -> bool + Sync),
}

/// One contribution to call.
#[derive(Debug, Clone, PartialEq)]
pub struct Planned {
    /// The contributor.
    pub plugin: PluginId,
    /// Its handler, also the contribution's name in the answer.
    pub handler: String,
    /// Its `priority` (0 when absent or not an integer).
    pub priority: i32,
}

/// A contribution left out, and why; it becomes one of the answer's `errors`.
#[derive(Debug, Clone, PartialEq)]
pub struct Skipped {
    /// The contributor.
    pub plugin: PluginId,
    /// Its handler when it names one, else `#<index>` of the entry in its slot list.
    pub contribution: String,
    /// Why.
    pub message: String,
}

/// An entry as read here; only what a data slot's call needs.
struct Entry {
    handler: String,
    priority: i32,
    before: Vec<String>,
    after: Vec<String>,
    serves: Option<BTreeMap<String, Vec<String>>>,
    live: bool,
    when: Option<When>,
}

fn read_entry(v: &Value) -> Result<Entry, String> {
    let handler = v
        .get("handler")
        .and_then(Value::as_str)
        .ok_or("has no `handler`: a data slot calls one")?;
    check_handler(handler)?;
    let ids = |key: &str| -> Vec<String> {
        v.get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|id| PluginId::parse(id).is_ok())
            .map(str::to_owned)
            .collect()
    };
    let serves = match v.get("for") {
        None => None,
        Some(f) => Some(
            serde_json::from_value(f.clone())
                .map_err(|_| "`for` must map a context field to a list of values")?,
        ),
    };
    let when = read_when(v)?;
    // As a view slot reads it (`slot_view`): an integer, 0 when absent.
    let priority = match v.get("priority") {
        None => 0,
        Some(p) => p
            .as_i64()
            .and_then(|p| i32::try_from(p).ok())
            .ok_or("`priority` must be an integer")?,
    };
    Ok(Entry {
        handler: handler.to_owned(),
        priority,
        before: ids("before"),
        after: ids("after"),
        serves,
        live: v.get("live").and_then(Value::as_bool).unwrap_or(false),
        when,
    })
}

/// An entry's `when`, as written, checked as off a menu (`context` refused); none when it has
/// none.
pub(super) fn read_when(v: &Value) -> Result<Option<When>, String> {
    let Some(w) = v.get("when") else {
        return Ok(None);
    };
    let when: When =
        serde_json::from_value(w.clone()).map_err(|e| format!("`when` cannot be read: {e}"))?;
    when.check(false)?;
    Ok(Some(when))
}

/// Refuses a `when` the core cannot judge for a slot's owner: `file`, a fact of the shell.
pub(super) fn check_judgeable(when: &When) -> Result<(), String> {
    if when.file.is_some() {
        return Err(
            "`when.file` is judged by the shell; the core cannot judge it on a slot \
                    call"
                .into(),
        );
    }
    Ok(())
}

/// Why every `slot.call` would leave entry `raw` of `contributor` out of a data slot, whatever
/// its args and settings: the entry does not read, its plugin has no backend to answer its
/// handler, or its `when` cannot be judged ([`check_judgeable`]). For the check made when an
/// agent's plugin is read ([`super::lent_slots`]).
pub(super) fn check_data_entry(raw: &Value, contributor: &Manifest) -> Result<(), String> {
    let entry = read_entry(raw)?;
    if contributor.backend.is_none() {
        let plugin = &contributor.id;
        return Err(format!(
            "{plugin} has no backend to answer {:?}",
            entry.handler
        ));
    }
    entry.when.as_ref().map_or(Ok(()), check_judgeable)
}

/// Whether `when` holds for a contributor, judged by the core: `setting` against its values,
/// `workspaceHas` against the folder. `file` is a fact of the shell, which the core cannot
/// judge: such an entry is refused with why.
pub(super) fn judge(when: &When, c: &Contributor<'_>) -> Result<bool, String> {
    check_judgeable(when)?;
    let settings_hold = when
        .setting
        .iter()
        .flatten()
        .all(|(k, v)| c.settings.get(k) == Some(v));
    let paths_hold = when.workspace_paths().iter().all(|p| (c.workspace_has)(p));
    Ok(settings_hold && paths_hold)
}

/// The contributions to `slot_id` that this call reaches, in the order the slot's kind wants,
/// and those left out with why. The owner's own contributions are never called: it is the
/// caller, and its backend answers one message at a time, so calling itself would wait out
/// the timeout.
pub fn plan(
    owner: &PluginId,
    slot_id: &str,
    offer: &OfferEntry,
    args: &Map<String, Value>,
    live: bool,
    added: &[Contributor<'_>],
) -> (Vec<Planned>, Vec<Skipped>) {
    let by_value = offer
        .by
        .as_deref()
        .and_then(|by| Some((by, args.get(by)?.as_str()?)));
    let mut found: Vec<(Planned, Entry)> = Vec::new();
    let mut skipped = Vec::new();
    for c in added.iter().filter(|c| &c.manifest.id != owner) {
        let Some(list) = c.manifest.contribute.other.get(slot_id) else {
            continue;
        };
        for (i, raw) in list.iter().enumerate() {
            match consider(c, raw, live, by_value) {
                Considered::Call(entry) => {
                    let planned = Planned {
                        plugin: c.manifest.id.clone(),
                        handler: entry.handler.clone(),
                        priority: entry.priority,
                    };
                    found.push((planned, entry));
                }
                Considered::Skip(message) => skipped.push(Skipped {
                    plugin: c.manifest.id.clone(),
                    contribution: raw
                        .get("handler")
                        .and_then(Value::as_str)
                        .map_or_else(|| format!("#{i}"), str::to_owned),
                    message,
                }),
                Considered::Pass => {}
            }
        }
    }
    // Priority first, higher before; ties keep the order added, then the manifest's.
    found.sort_by_key(|(p, _)| std::cmp::Reverse(p.priority));
    let planned = match offer.kind {
        SlotKind::One => found.into_iter().take(1).map(|(p, _)| p).collect(),
        SlotKind::Chain => chain_order(found),
        SlotKind::Many | SlotKind::Menu => found.into_iter().map(|(p, _)| p).collect(),
    };
    (planned, skipped)
}

/// What a call does with one entry of a contributor.
enum Considered {
    /// Calls it.
    Call(Entry),
    /// Leaves it out, and says why in the answer's `errors`.
    Skip(String),
    /// Passes it by without a word: not live on a live call, not serving the `by` value, or
    /// its `when` does not hold.
    Pass,
}

/// Reads entry `raw` of `c` and judges it for this call: `live` takes only live entries, and
/// `by_value` (the offer's `by` field and its value in the call) only those that serve it, or
/// serve every value (no `for`, or no list for that field).
fn consider(
    c: &Contributor<'_>,
    raw: &Value,
    live: bool,
    by_value: Option<(&str, &str)>,
) -> Considered {
    let entry = match read_entry(raw) {
        Ok(e) if c.manifest.backend.is_none() => {
            let plugin = &c.manifest.id;
            return Considered::Skip(format!("{plugin} has no backend to answer {:?}", e.handler));
        }
        Ok(e) => e,
        Err(why) => return Considered::Skip(why),
    };
    if live && !entry.live {
        return Considered::Pass;
    }
    if let (Some((by, value)), Some(serves)) = (by_value, &entry.serves)
        && serves
            .get(by)
            .is_some_and(|vals| !vals.iter().any(|v| v == value))
    {
        return Considered::Pass;
    }
    match entry.when.as_ref().map_or(Ok(true), |w| judge(w, c)) {
        Err(why) => Considered::Skip(why),
        Ok(false) => Considered::Pass,
        Ok(true) => Considered::Call(entry),
    }
}

/// A chain's order: `before` and `after` (plugin ids) win over priority. Each step goes after
/// every step of the plugins its `after` names and before every step of those its `before`
/// names; among the steps free to go, the first by priority goes. A cycle cannot be honoured:
/// its steps keep the priority order.
fn chain_order(found: Vec<(Planned, Entry)>) -> Vec<Planned> {
    let n = found.len();
    // preds[i]: the steps that must run before step i.
    let preds: Vec<Vec<usize>> = (0..n)
        .map(|i| {
            (0..n)
                .filter(|&j| j != i)
                .filter(|&j| {
                    let (pi, ei) = &found[i];
                    let (pj, ej) = &found[j];
                    pi.plugin != pj.plugin
                        && (ei.after.iter().any(|a| a == pj.plugin.as_str())
                            || ej.before.iter().any(|b| b == pi.plugin.as_str()))
                })
                .collect()
        })
        .collect();
    let mut placed = vec![false; n];
    let mut order = Vec::with_capacity(n);
    while order.len() < n {
        let free = (0..n).find(|&i| !placed[i] && preds[i].iter().all(|&j| placed[j]));
        // A cycle: the first step not placed goes, by priority.
        let next = free.or_else(|| (0..n).find(|&i| !placed[i]));
        let Some(i) = next else { break };
        placed[i] = true;
        order.push(i);
    }
    let mut slots: Vec<Option<Planned>> = found.into_iter().map(|(p, _)| Some(p)).collect();
    order.into_iter().filter_map(|i| slots[i].take()).collect()
}

#[cfg(test)]
#[path = "slot_plan_tests.rs"]
mod tests;
