//! Reading the manifest's `contribute` map ([`parse`]): each typed slot's entries are read,
//! each entry checked, then the slot's names checked unique; another plugin's slot is kept as
//! written.

use super::{CardEntry, Contributions, StatusEntry, TabEntry};
use crate::plugin::keys::{check_keys, has_system_modifier};
use crate::plugin::names::{PluginId, check_card_kind, check_entry_id, check_handler, check_icon};
use crate::plugin::names::{RESERVED_IDS, check_view_path};
use crate::plugin::power_ui::{ViewRuntime, check_lent_runtime, check_runtime};
use crate::plugin::slots::{
    CommandEntry, FenceEntry, LinkEntry, MenuEntry, PaneEntry, SearchEntry, ViewerEntry,
    WidgetEntry, WorkingFolderEntry, check_bar, check_end_actions, check_fence_langs, check_match,
    check_menu_action, check_menu_places, check_opt_icon, check_scheme, check_scope, check_title,
    check_widget_props,
};
use crate::plugin::tab_places::{check_places, check_unique_anchors};
use crate::plugin::when::check_when;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Every core slot a manifest may fill, as [`parse_slot`] reads them: another id owned by a
/// reserved id (`shell.tabs`) is refused, naming these.
pub const CORE_SLOTS: [&str; 12] = [
    "shell.tab",
    "shell.status",
    "shell.pane",
    "shell.command",
    "shell.menu",
    "shell.viewer",
    "shell.search",
    "shell.link",
    "shell.fence",
    "shell.widget",
    "conversation.card",
    "conversation.workingFolder",
];

/// Reads and checks the `contribute` map. A reserved key a command claims is dropped and said
/// in `warnings`; every other fault refuses the manifest.
pub fn parse(
    map: BTreeMap<String, Vec<Value>>,
    warnings: &mut Vec<String>,
) -> Result<Contributions, String> {
    let mut out = Contributions::default();
    for (slot, list) in map {
        parse_slot(&mut out, slot, list, warnings)?;
    }
    check_menu_commands(&out)?;
    Ok(out)
}

/// Reads one slot of the map into `out`.
fn parse_slot(
    out: &mut Contributions,
    slot: String,
    list: Vec<Value>,
    warnings: &mut Vec<String>,
) -> Result<(), String> {
    let s = slot.as_str();
    match s {
        "shell.tab" => {
            out.tabs = typed(s, list, check_tab, |t| &t.id)?;
            check_unique_anchors(&out.tabs)?;
        }
        "shell.status" => out.status = typed(s, list, check_status, |st| &st.id)?,
        "conversation.card" => out.cards = typed(s, list, check_card, |c| &c.kind)?,
        "shell.pane" => out.panes = typed(s, list, check_pane, |p| &p.id)?,
        "shell.command" => out.commands = commands(s, list, warnings)?,
        "shell.menu" => {
            out.menus = typed(s, list, check_menu, |m| &m.id)?;
            out.menus.iter_mut().for_each(MenuEntry::normalize_places);
        }
        "shell.viewer" => out.viewers = typed(s, list, check_viewer, |v| &v.id)?,
        "shell.search" => out.search = typed(s, list, check_search, |p| &p.id)?,
        "shell.link" => out.links = typed(s, list, check_link, |l| &l.scheme)?,
        "shell.fence" => out.fences = fences(s, list)?,
        "shell.widget" => out.widgets = typed(s, list, check_widget, |w| &w.id)?,
        "conversation.workingFolder" => out.working_folder = working_folder(s, list)?,
        _ => {
            check_kept_slot(s, &list)?;
            out.other.insert(slot, list);
        }
    }
    Ok(())
}

/// The entries of a typed slot, each read and passed through `check`, their `name`s unique.
fn typed<T: DeserializeOwned>(
    slot: &str,
    list: Vec<Value>,
    check: fn(&T) -> Result<(), String>,
    name: fn(&T) -> &String,
) -> Result<Vec<T>, String> {
    let list: Vec<T> = entries(slot, list)?;
    for (i, entry) in list.iter().enumerate() {
        at(slot, i, check(entry))?;
    }
    unique(slot, list.iter().map(|e| name(e).as_str()))?;
    Ok(list)
}

fn check_tab(t: &TabEntry) -> Result<(), String> {
    check_entry_id(&t.id)?;
    check_view_path(&t.view)?;
    check_runtime(t.runtime, t.shadow)?;
    check_title(&t.title)?;
    check_opt_icon(t.icon.as_ref())?;
    if let Some(after) = &t.after {
        PluginId::parse(after).map_err(|e| format!("`after`: {e}"))?;
    }
    check_places(&t.places)?;
    check_when(t.when.as_ref(), false)
}

/// Refuses a tab placed after its own plugin's tabs: `after` names another plugin. Run once
/// the manifest's id is known, which [`parse`] does not take.
pub fn check_tabs_after(own: &PluginId, tabs: &[TabEntry]) -> Result<(), String> {
    match tabs
        .iter()
        .find(|t| t.after.as_deref() == Some(own.as_str()))
    {
        Some(t) => Err(format!(
            "shell.tab {:?}: `after` names the plugin itself ({own}); name another plugin",
            t.id
        )),
        None => Ok(()),
    }
}

fn check_status(st: &StatusEntry) -> Result<(), String> {
    check_entry_id(&st.id)?;
    match (&st.handler, &st.view) {
        (Some(_), None) if st.acts_for_person => {
            Err("`actsForPerson` needs a `view`, not a `handler`".to_owned())
        }
        // A handler's value is drawn by the shell: there is no view to run anywhere.
        (Some(_), None) if st.runtime == ViewRuntime::Page => {
            Err("`runtime` needs a `view`, not a `handler`".to_owned())
        }
        (Some(h), None) => check_handler(h),
        (None, Some(v)) => check_view_path(v),
        _ => Err("needs either `handler` or `view`, not both".to_owned()),
    }?;
    check_runtime(st.runtime, st.shadow)?;
    st.icon.as_deref().map_or(Ok(()), check_icon)?;
    check_when(st.when.as_ref(), false)
}

fn check_card(c: &CardEntry) -> Result<(), String> {
    check_card_kind(&c.kind)?;
    check_view_path(&c.view)?;
    check_runtime(c.runtime, c.shadow)
}

fn check_pane(p: &PaneEntry) -> Result<(), String> {
    check_entry_id(&p.id)?;
    check_title(&p.title)?;
    check_opt_icon(p.icon.as_ref())?;
    check_bar(&p.bar)?;
    check_view_path(&p.view)?;
    check_runtime(p.runtime, p.shadow)?;
    p.badge
        .as_ref()
        .map_or(Ok(()), |b| check_handler(&b.handler))?;
    check_when(p.when.as_ref(), false)
}

fn check_menu(m: &MenuEntry) -> Result<(), String> {
    check_entry_id(&m.id)?;
    check_menu_places(m)?;
    check_opt_icon(m.icon.as_ref())?;
    check_menu_action(m)?;
    check_when(m.when.as_ref(), true)
}

fn check_viewer(v: &ViewerEntry) -> Result<(), String> {
    check_entry_id(&v.id)?;
    check_title(&v.title)?;
    check_opt_icon(v.icon.as_ref())?;
    check_match(&v.matches)?;
    check_view_path(&v.view)?;
    check_runtime(v.runtime, v.shadow)
}

fn check_search(p: &SearchEntry) -> Result<(), String> {
    check_entry_id(&p.id)?;
    check_title(&p.title)?;
    check_opt_icon(p.icon.as_ref())?;
    check_handler(&p.handler)?;
    check_when(p.when.as_ref(), false)
}

fn check_link(l: &LinkEntry) -> Result<(), String> {
    check_scheme(&l.scheme)?;
    check_handler(&l.handler)?;
    l.preview.as_deref().map_or(Ok(()), check_handler)
}

fn check_fence(f: &FenceEntry) -> Result<(), String> {
    check_entry_id(&f.id)?;
    f.title.as_deref().map_or(Ok(()), check_title)?;
    check_fence_langs(&f.langs)?;
    check_view_path(&f.frame)
}

fn check_widget(w: &WidgetEntry) -> Result<(), String> {
    check_entry_id(&w.id)?;
    w.title.as_deref().map_or(Ok(()), check_title)?;
    check_opt_icon(w.icon.as_ref())?;
    check_view_path(&w.view)?;
    check_runtime(w.runtime, w.shadow)?;
    check_widget_props(&w.props)?;
    check_when(w.when.as_ref(), false)
}

/// `shell.command`: a command's keys lose the reserved ones (said in `warnings`), so a
/// `global` command must keep at least one.
fn commands(
    slot: &str,
    list: Vec<Value>,
    warnings: &mut Vec<String>,
) -> Result<Vec<CommandEntry>, String> {
    let mut list: Vec<CommandEntry> = entries(slot, list)?;
    for (i, c) in list.iter_mut().enumerate() {
        at(slot, i, check_command(c))?;
        let where_ = format!("contribute[{slot:?}][{i}]");
        c.keys.0 = check_keys(&where_, std::mem::take(&mut c.keys.0), warnings)
            .map_err(|e| format!("{where_}: {e}"))?;
        if c.global && c.keys.0.is_empty() {
            return Err(format!(
                "{where_}: `global` needs `keys` (a reserved key is dropped)"
            ));
        }
        // A system-wide key without a modifier would take that key from every program.
        if c.global
            && let Some(bare) = c.keys.0.iter().find(|k| !has_system_modifier(k))
        {
            return Err(format!(
                "{where_}: `global` key {bare:?} needs Mod, Ctrl or Alt in it"
            ));
        }
    }
    unique(slot, list.iter().map(|c| c.id.as_str()))?;
    Ok(list)
}

/// A command's fields but its keys.
fn check_command(c: &CommandEntry) -> Result<(), String> {
    check_entry_id(&c.id)?;
    check_title(&c.title)?;
    check_opt_icon(c.icon.as_ref())?;
    match (&c.handler, &c.link, &c.event) {
        (Some(h), None, None) => check_handler(h),
        (None, Some(l), None) if !l.trim().is_empty() => Ok(()),
        (None, Some(_), None) => Err("`link` is empty".to_owned()),
        (None, None, Some(e)) => check_entry_id(e).map_err(|e| format!("event: {e}")),
        _ => Err("needs exactly one of `handler`, `link` and `event`".to_owned()),
    }?;
    c.scope.as_deref().map_or(Ok(()), check_scope)?;
    check_when(c.when.as_ref(), false)
}

/// `shell.fence`: ids unique, and a language drawn by one fence only.
fn fences(slot: &str, list: Vec<Value>) -> Result<Vec<FenceEntry>, String> {
    let list = typed(slot, list, check_fence, |f| &f.id)?;
    unique(
        slot,
        list.iter().flat_map(|f| f.langs.iter().map(String::as_str)),
    )?;
    Ok(list)
}

/// `conversation.workingFolder`: of kind *one*, so a plugin fills it at most once.
fn working_folder(slot: &str, list: Vec<Value>) -> Result<Vec<WorkingFolderEntry>, String> {
    let list: Vec<WorkingFolderEntry> = entries(slot, list)?;
    for (i, w) in list.iter().enumerate() {
        at(slot, i, check_handler(&w.handler))?;
        at(slot, i, check_end_actions(&w.end))?;
    }
    if list.len() > 1 {
        return Err(format!(
            "contribute[{slot:?}]: a plugin fills it once, not {} times",
            list.len()
        ));
    }
    Ok(list)
}

fn entries<T: DeserializeOwned>(slot: &str, list: Vec<Value>) -> Result<Vec<T>, String> {
    list.into_iter()
        .enumerate()
        .map(|(i, v)| {
            serde_json::from_value(v).map_err(|e| format!("contribute[{slot:?}][{i}]: {e}"))
        })
        .collect()
}

fn unique<'a>(slot: &str, ids: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for id in ids {
        if !seen.insert(id) {
            return Err(format!("contribute[{slot:?}]: {id:?} appears twice"));
        }
    }
    Ok(())
}

fn at(slot: &str, i: usize, r: Result<(), String>) -> Result<(), String> {
    r.map_err(|e| format!("contribute[{slot:?}][{i}]: {e}"))
}

/// A slot kept as written: another plugin's, each entry an object.
/// The rest of an entry to a plugin's slot is read when it is used, against the owner's offer
/// (the contributor cannot know it); only a `view` is checked now, since the core declares it
/// to the shell ([`Contributions::lent_views`]) and the catalog checks its file exists, with
/// its `runtime` and `shadow`, which say where the shell runs it.
fn check_kept_slot(slot: &str, list: &[Value]) -> Result<(), String> {
    match slot.split_once('.').map(|(o, n)| (o, n.is_empty())) {
        Some((o, false)) if RESERVED_IDS.contains(&o) => {
            // Every core slot is typed in `parse_slot`: one that reaches here is unknown.
            return Err(format!(
                "contribute: unknown core slot {slot:?}; the core's slots are {}",
                CORE_SLOTS.join(", ")
            ));
        }
        Some((o, false)) if PluginId::parse(o).is_ok() => {}
        _ => {
            return Err(format!(
                "contribute: {slot:?} is not a slot id (<owner>.<name>)"
            ));
        }
    }
    for (i, v) in list.iter().enumerate() {
        if !v.is_object() {
            return Err(format!("contribute[{slot:?}][{i}]: must be an object"));
        }
        let view = match v.get("view") {
            Some(Value::String(view)) => check_view_path(view),
            Some(_) => Err("`view` must be a string".into()),
            None => Ok(()),
        };
        // Judged like a tab's: the lending plugin's own flag, against its own grant.
        let acts = match v.get("actsForPerson") {
            None | Some(Value::Bool(false)) => Ok(()),
            Some(Value::Bool(true)) if v.get("view").is_some() => Ok(()),
            Some(Value::Bool(true)) => Err("`actsForPerson` needs a `view`".to_owned()),
            Some(_) => Err("`actsForPerson` must be a boolean".to_owned()),
        };
        at(slot, i, view.and(acts).and_then(|()| check_lent_runtime(v)))?;
    }
    Ok(())
}

/// A menu item's `command` names one of this plugin's own commands.
fn check_menu_commands(c: &Contributions) -> Result<(), String> {
    for (i, m) in c.menus.iter().enumerate() {
        if let Some(cmd) = &m.command
            && !c.commands.iter().any(|k| &k.id == cmd)
        {
            return Err(format!(
                "contribute[\"shell.menu\"][{i}]: `command` {cmd:?} is not a `shell.command` \
                 of this plugin"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "contribute_hostile_tests.rs"]
mod tests;
