//! Helpers of the Files plugin's handlers: the view's folder, its notices, the editor's options,
//! the actions relayed to the view and the Search handlers.

use crate::limits::{Limits, OnDiskChange};
use crate::rg::Programs;
use crate::root;
use crate::search;
use crate::workspace::Workspace;
use papote_plugin_sdk::{Args, Outbox};
use serde_json::{Value, json};
use std::borrow::Cow;

/// The view's `folder` taken out of a handler's `params` (each handler checks its own keys), with
/// the worktree it names: the one of the handler's name (`wt.s<slug>.`) first, else `folder`'s
/// slug; none for an absent, `null` or empty `folder`.
pub(crate) fn take_folder(params: &Value, named: Option<String>) -> Result<(Cow<'_, Value>, Option<String>), String> {
    let Some(given) = params.get("folder") else {
        return Ok((Cow::Borrowed(params), named));
    };
    let slug = match given {
        Value::Null => None,
        Value::String(s) if s.is_empty() => None,
        Value::String(s) => Some(s.clone()),
        _ => return Err("folder must be a worktree's name, or null".to_owned()),
    };
    let mut rest = params.clone();
    if let Some(map) = rest.as_object_mut() {
        map.remove("folder");
    }
    Ok((Cow::Owned(rest), named.or(slug)))
}

/// A notice to the view about a file of the root `folder` ([`Workspace::folder`]): with that
/// `folder` when it is not the workspace folder, so that a view acts on it only while it shows
/// that root.
pub(crate) fn notice(folder: &str, mut data: Value) -> Value {
    if !folder.is_empty() {
        data["folder"] = json!(folder);
    }
    data
}

/// The workspace folder's host path: `rg` names back the path the runner put in place of
/// `${workspace}` ([`root::probe_args`]).
pub(crate) fn workspace_host_path(ws: &Workspace, programs: &mut dyn Programs) -> Result<String, String> {
    let out = programs.run(&ws.root, "rg", &root::probe_args(), Some(10_000))?;
    root::parse_probe(&String::from_utf8_lossy(&out.stderr)).ok_or_else(|| "rg did not name the workspace folder back".to_owned())
}

/// The editor's options from Files' settings, for the view: the widget's live options
/// (`EditorOptions`), the view's own auto save (`autoSave`, `autoSaveDelayMs`), and
/// `onDiskChange`, which the view reads for the words of a clash (`editor.changes` acts on it).
pub(crate) fn editor_options(limits: &Limits) -> Value {
    json!({
        "liveDebounceMs": limits.live_debounce_ms,
        "liveMaxKB": limits.live_max_kb,
        "inlayHints": limits.inlay_hints,
        "autoSave": limits.auto_save,
        "autoSaveDelayMs": limits.auto_save_delay_ms,
        "onDiskChange": match limits.on_disk_change {
            OnDiskChange::Merge => "merge",
            OnDiskChange::Ask => "ask",
        },
    })
}

/// Sends the view the action a menu item or command asked for.
pub(crate) fn relay(result: Result<Value, String>, out: &mut Outbox) -> Result<Value, String> {
    out.event("action", result?);
    Ok(json!({}))
}

/// The Search side of the Files tab: `search.run { query, regex?, caseSensitive? }` counts per
/// file over the workspace, `search.file { path, query, … }` the matching lines of one file. The
/// agent's search, so the same skips (decision 12) and the same bounds. Each line of
/// `search.file` carries the `ranges` of its matches, for the highlight ([`crate::ranges`]).
pub(crate) fn search_handler(ws: &Workspace, limits: &Limits, programs: &mut dyn Programs, params: &Value, one: bool) -> Result<Value, String> {
    let given = Args::new(params);
    given.only_for(
        if one {
            &["path", "query", "regex", "caseSensitive"]
        } else {
            &["query", "regex", "caseSensitive"]
        },
        "this tool",
    )?;
    let mut args = json!({
        "query": given.string("query")?,
        "regex": given.flag("regex")?,
        "caseSensitive": given.flag("caseSensitive")?,
    });
    if one {
        args["path"] = json!(given.string("path")?);
    }
    search::search_marked(ws, limits, programs, &Args::new(&args), one)
}
