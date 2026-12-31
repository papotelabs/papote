//! The checks of the slot entries [`super`] types: names, places, scopes, props, languages,
//! schemes. A child of `slots`, which re-exports them to the rest of `plugin`.

use super::{EndAction, MenuEntry, PropType, RESERVED_SCHEMES, VIEWERS_SUBMENU, ViewerMatch};
use crate::plugin::names::{PluginId, check_entry_id, check_handler, check_icon};
use crate::plugin::prepared::{
    CONVERSATION_ITEM_PLACE, NEW_MENU_PLACE, START_PLACE, check_prepared,
};

/// Most end actions a `conversation.workingFolder` entry declares.
const MAX_END_ACTIONS: usize = 5;

/// Longest title of an end action, in characters: it is a menu item.
const MAX_END_TITLE: usize = 40;

/// `end` of a `conversation.workingFolder` entry: at most [`MAX_END_ACTIONS`], each id
/// `[a-z][a-z0-9-]{0,31}` and unique, each title one line of 1 to [`MAX_END_TITLE`] characters,
/// an icon a Lucide name.
pub(in crate::plugin) fn check_end_actions(actions: &[EndAction]) -> Result<(), String> {
    if actions.len() > MAX_END_ACTIONS {
        return Err(format!("end: at most {MAX_END_ACTIONS} actions"));
    }
    let mut seen = std::collections::BTreeSet::new();
    for a in actions {
        if !is_end_action_id(&a.id) {
            return Err(format!(
                "end: {:?} is not an action id (a lowercase letter, then lowercase letters, digits or `-`, at most 32)",
                a.id
            ));
        }
        if !seen.insert(a.id.as_str()) {
            return Err(format!("end: {:?} appears twice", a.id));
        }
        let titles = std::iter::once(("title", a.title.as_str()))
            .chain(a.safe_title.as_deref().map(|t| ("safeTitle", t)));
        for (field, title) in titles {
            if title.trim().is_empty()
                || title.chars().count() > MAX_END_TITLE
                || title.contains(['\n', '\r'])
            {
                return Err(format!(
                    "end: the {field} of {:?} must be one line of 1 to {MAX_END_TITLE} characters",
                    a.id
                ));
            }
        }
        if a.safe_icon.is_some() && a.safe_title.is_none() {
            return Err(format!("end: {:?} has a safeIcon but no safeTitle", a.id));
        }
        for icon in [&a.icon, &a.safe_icon].into_iter().flatten() {
            check_icon(icon).map_err(|e| format!("end: {e}"))?;
        }
    }
    Ok(())
}

/// `[a-z][a-z0-9-]{0,31}`: an end action's id.
fn is_end_action_id(id: &str) -> bool {
    let mut chars = id.chars();
    id.len() <= 32
        && chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Most props a widget declares.
const MAX_WIDGET_PROPS: usize = 32;

/// `props` of a `shell.widget` entry: at most 32, each named by the settings key rule (a letter
/// then letters, digits or `_`, at most 64).
pub(in crate::plugin) fn check_widget_props(
    props: &std::collections::BTreeMap<String, PropType>,
) -> Result<(), String> {
    if props.len() > MAX_WIDGET_PROPS {
        return Err(format!("props: at most {MAX_WIDGET_PROPS} props"));
    }
    for name in props.keys() {
        let mut chars = name.chars();
        let ok = name.len() <= 64
            && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !ok {
            return Err(format!(
                "props: {name:?} is not a prop name (a letter then letters, digits or `_`, at most 64)"
            ));
        }
    }
    Ok(())
}

/// Longest fence language.
const MAX_FENCE_LANG: usize = 32;

/// `langs` of a `shell.fence` entry: at least one, each lower case ASCII letters, digits, `-`,
/// `_` or `+`, starting with a letter, at most 32 characters, none twice.
pub(in crate::plugin) fn check_fence_langs(langs: &[String]) -> Result<(), String> {
    if langs.is_empty() {
        return Err("langs: at least one language".to_owned());
    }
    let mut seen = std::collections::BTreeSet::new();
    for lang in langs {
        let ok = lang.len() <= MAX_FENCE_LANG
            && lang.starts_with(|c: char| c.is_ascii_lowercase())
            && lang.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '+')
            });
        if !ok {
            return Err(format!(
                "langs: {lang:?} is not a fence language (lower case letters, digits, - _ +, at most {MAX_FENCE_LANG})"
            ));
        }
        if !seen.insert(lang.as_str()) {
            return Err(format!("langs: {lang:?} is named twice"));
        }
    }
    Ok(())
}

/// A `title` that must say something.
pub(in crate::plugin) fn check_title(title: &str) -> Result<(), String> {
    if title.trim().is_empty() {
        Err("`title` is empty".into())
    } else {
        Ok(())
    }
}

/// An optional icon.
pub(in crate::plugin) fn check_opt_icon(icon: Option<&String>) -> Result<(), String> {
    icon.map_or(Ok(()), |i| check_icon(i))
}

/// `bar`: `right` or `tab:<tab id>`.
pub(in crate::plugin) fn check_bar(bar: &str) -> Result<(), String> {
    match bar.strip_prefix("tab:") {
        Some(tab) => check_entry_id(tab).map_err(|e| format!("`bar`: {e}")),
        None if bar == "right" => Ok(()),
        None => Err(format!(
            "`bar` {bar:?} must be \"right\" or \"tab:<tab id>\""
        )),
    }
}

/// `scope`: a core scope or a view's `<plugin>.<name>`.
pub(in crate::plugin) fn check_scope(scope: &str) -> Result<(), String> {
    if matches!(scope, "global" | "palette" | "editor" | "list") {
        return Ok(());
    }
    match scope.split_once('.') {
        Some((plugin, name)) if PluginId::parse(plugin).is_ok() => check_entry_id(name),
        _ => Err(format!(
            "`scope` {scope:?} must be global, palette, editor, list or <plugin>.<name>"
        )),
    }
}

/// Most places one `prepared` item names.
const MAX_PLACES: usize = 8;

/// The place of a menu item: exactly one of `place` and `places` (`places` only for a `prepared`
/// item, at most [`MAX_PLACES`], none twice), each in one of the forms of [`check_place`].
pub(in crate::plugin) fn check_menu_places(m: &MenuEntry) -> Result<(), String> {
    match (m.place.is_empty(), m.places.is_empty()) {
        (true, true) => return Err("needs a `place` (or `places` for a `prepared` item)".into()),
        (false, false) => return Err("sets `place` and `places`: use one".into()),
        _ => {}
    }
    if !m.places.is_empty() && m.prepared.is_none() {
        return Err("only a `prepared` item takes `places`".into());
    }
    if m.places.len() > MAX_PLACES {
        return Err(format!("`places` names at most {MAX_PLACES} places"));
    }
    let mut seen = std::collections::BTreeSet::new();
    for place in m.each_place() {
        if !seen.insert(place) {
            return Err(format!("`places` names {place:?} twice"));
        }
        check_place(place)?;
    }
    Ok(())
}

/// `place`, in one of its forms.
pub(in crate::plugin) fn check_place(place: &str) -> Result<(), String> {
    let bad = || {
        format!(
            "`place` {place:?} must be tab:<tab>/title, pane:<pane>/title, pane:<pane>/item, \
             conversation/message, {CONVERSATION_ITEM_PLACE}, {START_PLACE}, {NEW_MENU_PLACE} or \
             <plugin>.<menu>"
        )
    };
    if [
        "conversation/message",
        CONVERSATION_ITEM_PLACE,
        START_PLACE,
        NEW_MENU_PLACE,
    ]
    .contains(&place)
    {
        return Ok(());
    }
    if let Some(tab) = place
        .strip_prefix("tab:")
        .and_then(|r| r.strip_suffix("/title"))
    {
        return check_entry_id(tab).map_err(|_| bad());
    }
    if let Some(rest) = place.strip_prefix("pane:") {
        let pane = rest
            .strip_suffix("/title")
            .or_else(|| rest.strip_suffix("/item"))
            .ok_or_else(bad)?;
        let id = match pane.split_once(':') {
            Some((plugin, id)) => {
                PluginId::parse(plugin).map_err(|_| bad())?;
                id
            }
            None => pane,
        };
        return check_entry_id(id).map_err(|_| bad());
    }
    match place.split_once('.') {
        Some((owner, name)) if PluginId::parse(owner).is_ok() => {
            check_entry_id(name).map_err(|_| bad())
        }
        _ => Err(bad()),
    }
}

/// `submenu`: `core:viewers` or a handler.
fn check_submenu(submenu: &str) -> Result<(), String> {
    if submenu == VIEWERS_SUBMENU {
        Ok(())
    } else {
        check_handler(submenu).map_err(|e| format!("`submenu`: {e}"))
    }
}

/// `copy.fact`: a context fact's name, as `context` declares them (a letter, then letters,
/// digits, `_` or `-`, at most 64).
fn check_copy_fact(fact: &str) -> Result<(), String> {
    let mut chars = fact.chars();
    let ok = fact.len() <= 64
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "`copy.fact` {fact:?} is not a fact name (a letter, then letters, digits, _ or -)"
        ))
    }
}

/// A menu item does exactly one thing, and has a label unless its command gives one. The
/// place `start` (the New-conversation form's wand) takes presets only; a conversation's own
/// menu ([`CONVERSATION_ITEM_PLACE`]) takes neither a submenu nor a preset, which the shell
/// does not draw there.
pub(in crate::plugin) fn check_menu_action(m: &MenuEntry) -> Result<(), String> {
    let action = match (&m.command, &m.handler, &m.submenu, &m.prepared, &m.copy) {
        (Some(c), None, None, None, None) => {
            check_entry_id(c).map_err(|e| format!("`command`: {e}"))
        }
        (None, Some(h), None, None, None) => check_handler(h),
        (None, None, Some(s), None, None) => check_submenu(s),
        (None, None, None, Some(_), None) => check_prepared(m),
        (None, None, None, None, Some(c)) => check_copy_fact(&c.fact),
        _ => Err(
            "needs exactly one of `command`, `handler`, `submenu`, `prepared` and `copy`".into(),
        ),
    };
    action?;
    for place in m.each_place() {
        if (place == START_PLACE || place == NEW_MENU_PLACE) && m.prepared.is_none() {
            return Err(format!("the place {place:?} takes only `prepared` items"));
        }
        if place == CONVERSATION_ITEM_PLACE && (m.submenu.is_some() || m.prepared.is_some()) {
            return Err(format!(
                "the place {CONVERSATION_ITEM_PLACE:?} takes only `handler`, `command` and \
                 `copy` items: a conversation's menu draws no `submenu` and no `prepared` item"
            ));
        }
    }
    match (&m.title, &m.command) {
        (Some(t), _) => check_title(t),
        (None, Some(_)) => Ok(()),
        (None, None) => Err("needs a `title` (only a `command` item may omit it)".into()),
    }
}

/// `match`: at least one pattern; each mime `type/subtype` or `type/*`, each glob not empty.
pub(in crate::plugin) fn check_match(m: &ViewerMatch) -> Result<(), String> {
    if m.mime.is_empty() && m.glob.is_empty() {
        return Err("`match` needs a `mime` or a `glob`".into());
    }
    let token = |t: &str| {
        !t.is_empty()
            && t.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '+' | '-')
            })
    };
    for mime in &m.mime {
        let ok = mime
            .split_once('/')
            .is_some_and(|(ty, sub)| token(ty) && (sub == "*" || token(sub)));
        if !ok {
            return Err(format!(
                "`match.mime` {mime:?} must be type/subtype or type/*, lowercase"
            ));
        }
    }
    if let Some(g) = m
        .glob
        .iter()
        .find(|g| g.trim().is_empty() || g.contains('\\'))
    {
        return Err(format!("`match.glob` {g:?} must be a non-empty '/' glob"));
    }
    Ok(())
}

/// A scheme: a lowercase letter, then lowercase letters, digits, `+`, `-` or `.`; not the
/// core's.
pub(in crate::plugin) fn check_scheme(scheme: &str) -> Result<(), String> {
    let mut chars = scheme.chars();
    let ok = scheme.len() <= 32
        && chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '+' | '-' | '.'));
    if !ok {
        return Err(format!(
            "scheme {scheme:?} must be 1 to 32 lowercase letters, digits, '+', '-' or '.', \
             starting with a letter, without ':'"
        ));
    }
    if RESERVED_SCHEMES.contains(&scheme) {
        return Err(format!(
            "scheme {scheme:?} is reserved: no plugin may open it"
        ));
    }
    Ok(())
}
