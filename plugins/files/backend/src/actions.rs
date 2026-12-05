//! The Explorer's actions (wiki: Files plugin › The tab): a new file, a new folder, a rename or
//! move; and the `shell.menu` items and `shell.command`s Files lends, which the shell calls on
//! this backend and which the Files tab's view carries out (a dialog is the view's to draw): told
//! through a `view.event` when the tab is shown, else as a `route` to the tab with a hint.
//!
//! **Delete** (decisions 8 and 28) sends a file or a folder to the system trash through the host
//! interface `papote:trash` ([`crate::trash`]), and answers a token for the Undo: `file.trash`
//! and `file.restore`. Files never deletes for good: when the host cannot trash, nothing is
//! deleted and the person is told.

use crate::trash::{RestoreError, Trash, Undos};
use crate::workspace::{Workspace, io_error, refuse_git};
use papote_plugin_sdk::Args;
use serde_json::{Value, json};

/// The `shell.menu` items of Files' row menu (`files.tree-row`) and of its editor tabs' menu
/// (`files.editor-tab`), by their manifest id.
pub const MENU_ITEMS: [&str; 10] = [
    "open",
    "new-file",
    "new-folder",
    "rename",
    "delete",
    "tab-close",
    "tab-close-others",
    "tab-close-right",
    "tab-save",
    "tab-reveal",
];
/// The `shell.command`s whose handler is `command.run`, by their manifest id.
pub const COMMANDS: [&str; 4] = ["quick-open", "search-files", "new-file", "new-folder"];

/// A name the Explorer refuses to create or rename to: one that cannot be a single entry.
fn check_name(rel: &str) -> Result<(), String> {
    if rel.is_empty() {
        return Err("give a name".into());
    }
    refuse_git(rel)?;
    if let Some(c) = rel.chars().find(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*')) {
        return Err(format!("{rel}: the character {c:?} is not allowed in a file name"));
    }
    if rel.split('/').any(|s| s.ends_with(' ') || s.ends_with('.')) {
        return Err(format!("{rel}: a name may not end in a space or a dot"));
    }
    if let Some(s) = rel.split('/').find(|s| is_device_name(s)) {
        return Err(format!("{rel}: {s} is a reserved device name on Windows, with or without an extension"));
    }
    Ok(())
}

/// A name Windows reserves for a device (`nul`, `con`, `prn`, `aux`, `com1`-`com9`, `lpt1`-`lpt9`),
/// whatever its case and extension: `NUL.txt` is the device too.
fn is_device_name(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or(segment).to_ascii_lowercase();
    matches!(stem.as_str(), "nul" | "con" | "prn" | "aux")
        || (stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")) && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

/// `file.create { path }`: a new empty file, its folders made as needed; never over one.
pub fn create_file(ws: &Workspace, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["path"], "this tool")?;
    let t = ws.resolve(args.string("path")?)?;
    check_name(&t.rel)?;
    if let Some(parent) = t.abs.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io_error(&t.rel, &e))?;
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&t.abs)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => format!("{} already exists", t.rel),
            _ => io_error(&t.rel, &e),
        })?;
    Ok(json!({ "path": t.rel }))
}

/// `folder.create { path }`: a new folder, and those above it as needed; never over an entry.
pub fn create_folder(ws: &Workspace, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["path"], "this tool")?;
    let t = ws.resolve(args.string("path")?)?;
    check_name(&t.rel)?;
    if t.abs.exists() {
        return Err(format!("{} already exists", t.rel));
    }
    std::fs::create_dir_all(&t.abs).map_err(|e| io_error(&t.rel, &e))?;
    Ok(json!({ "path": t.rel }))
}

/// `file.rename { from, to }`: renames or moves a file or folder inside the workspace, making
/// the folders of `to` as needed. Refused over an existing entry (a change of letter case alone
/// is allowed), into itself, or for the workspace folder.
pub fn rename(ws: &Workspace, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["from", "to"], "this tool")?;
    let from = ws.resolve(args.string("from")?)?;
    let to = ws.resolve(args.string("to")?)?;
    if from.rel.is_empty() {
        return Err("the workspace folder itself cannot be renamed here".into());
    }
    refuse_git(&from.rel)?;
    check_name(&to.rel)?;
    let meta = std::fs::symlink_metadata(&from.abs).map_err(|e| io_error(&from.rel, &e))?;
    if from.rel == to.rel {
        return Ok(json!({ "from": from.rel, "to": to.rel, "dir": meta.is_dir() }));
    }
    if to.rel.starts_with(&format!("{}/", from.rel)) {
        return Err(format!("{} cannot be moved into itself", from.rel));
    }
    // A change of letter case alone finds `to` existing on a case-insensitive disk: there it is
    // `from` itself. On a case-sensitive disk it is another entry, never to be replaced.
    if std::fs::symlink_metadata(&to.abs).is_ok() && !same_entry(ws, &from.rel, &to.rel) {
        return Err(format!("{} already exists: nothing was renamed", to.rel));
    }
    if let Some(parent) = to.abs.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io_error(&to.rel, &e))?;
    }
    std::fs::rename(&from.abs, &to.abs).map_err(|e| io_error(&from.rel, &e))?;
    Ok(json!({ "from": from.rel, "to": to.rel, "dir": meta.is_dir() }))
}

/// `file.trash { path }`: moves a file or a folder (whole) to the system trash. Refused for the
/// workspace folder, anything in `.git` and an entry that is not there. Answers
/// `{ path, dir, token }`: `token` undoes it with `file.restore`, or is null when the host kept
/// no undo copy (the item is over its size cap). A folder's unsaved buffers are the view's to
/// warn about.
pub fn trash(ws: &Workspace, trash: &mut dyn Trash, undos: &mut Undos, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["path"], "this tool")?;
    let t = ws.resolve(args.string("path")?)?;
    if t.rel.is_empty() {
        return Err("the workspace folder itself cannot be deleted".into());
    }
    refuse_git(&t.rel)?;
    let meta = std::fs::symlink_metadata(&t.abs).map_err(|e| io_error(&t.rel, &e))?;
    let dir = meta.is_dir();
    // The workspace is `/workspace` in the component: the path the host takes.
    let guest = t.abs.to_string_lossy().replace('\\', "/");
    let token = trash.trash(&guest)?;
    if let Some(token) = &token {
        undos.remember(token.clone(), t.rel.clone(), dir);
    }
    Ok(json!({ "path": t.rel, "dir": dir, "token": token }))
}

/// `file.restore { token }`: puts back what `file.trash` deleted, from the host's copy. Answers
/// `{ path, dir }`. Never over an entry: when something is at the place again, nothing is
/// restored (and the token stays, for when the place is free).
pub fn restore(trash: &mut dyn Trash, undos: &mut Undos, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["token"], "this tool")?;
    let token = args.string("token")?;
    let Some(undo) = undos.get(token).cloned() else {
        return Err(GONE.into());
    };
    match trash.restore(token) {
        Ok(()) => {
            undos.forget(token);
            Ok(json!({ "path": undo.path, "dir": undo.dir }))
        }
        Err(RestoreError::Exists) => Err(format!("{} exists again: nothing was restored", undo.path)),
        Err(RestoreError::Gone) => {
            undos.forget(token);
            Err(GONE.into())
        }
        Err(RestoreError::Other(why)) => Err(why),
    }
}

/// The answer to a restore whose copy is no longer there.
const GONE: &str = "that delete can no longer be undone";

/// Whether `to`, found existing, is `from` itself: the two differ in letter case only and the
/// disk matched them ignoring case. Told by the names on disk, as a component has no file
/// identity (inode, file index) to compare: at each segment where the two differ, `to`'s
/// spelling must not be an entry of its own in the folder; when it is, the disk tells the two
/// apart and `to` is another entry. A folder that cannot be listed counts as another entry.
fn same_entry(ws: &Workspace, from: &str, to: &str) -> bool {
    if from.to_lowercase() != to.to_lowercase() {
        return false;
    }
    let (from, to): (Vec<&str>, Vec<&str>) = (from.split('/').collect(), to.split('/').collect());
    if from.len() != to.len() {
        return false;
    }
    let mut dir = ws.root.clone();
    for (f, t) in from.iter().zip(&to) {
        if f != t {
            let Ok(entries) = std::fs::read_dir(&dir) else { return false };
            if entries.filter_map(Result::ok).any(|e| e.file_name().to_str() == Some(t)) {
                return false;
            }
        }
        dir.push(f);
    }
    true
}

/// `menu.run { workspace, place, context: { path, dir? }, item }`: checks the row's or the tab's
/// facts and answers the view's `action` to send (a tab's file may be gone from the disk).
pub fn menu(ws: &Workspace, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["workspace", "place", "context", "item", "args"], "this tool")?;
    let item = args.string("item")?;
    if !MENU_ITEMS.contains(&item) {
        return Err(format!("no menu item {item}"));
    }
    let context = &params["context"];
    let path = context["path"].as_str().ok_or("the menu came without the row's path")?;
    let t = ws.resolve(path)?;
    let dir = context["dir"].as_bool().unwrap_or_else(|| t.abs.is_dir());
    Ok(json!({ "action": item, "path": t.rel, "dir": dir }))
}

/// The address hint naming the command the Files tab carries out: `/w/<ws>/files?do=quick-open`.
pub const DO_HINT: &str = "do";

/// What a command asks: the `action` to relay to the view when the person is on the Files tab;
/// else a `route` to the tab with the command as a hint, which the shell follows.
#[derive(Debug, PartialEq)]
pub enum CommandAnswer {
    Relay(Value),
    Route(Value),
}

/// `command.run { workspace, command, context: { route?, args? } }`. On the Files tab
/// (`context.route` is one of its addresses) the view is there: the command is relayed to it as
/// an `action`, so the address and Back stay as they were. Anywhere else the answer is the route
/// `{ tab: "files", query: { do: <command> } }`: the shell opens the tab, and the view carries
/// the hint out and drops it, keeping the file it had open.
pub fn command(params: &Value) -> Result<CommandAnswer, String> {
    let args = Args::new(params);
    args.only_for(&["workspace", "command", "context"], "this tool")?;
    let workspace = args.string("workspace")?;
    let command = args.string("command")?;
    if !COMMANDS.contains(&command) {
        return Err(format!("no command {command}"));
    }
    let here = params["context"]["route"].as_str().unwrap_or_default();
    let mut query = serde_json::Map::new();
    query.insert(DO_HINT.into(), json!(command));
    Ok(if on_files_tab(workspace, here) {
        CommandAnswer::Relay(json!({ "action": command }))
    } else {
        CommandAnswer::Route(json!({ "tab": "files", "query": query }))
    })
}

/// Whether `route` is an address of the Files tab of `workspace`: its root or a file in it.
pub fn on_files_tab(workspace: &str, route: &str) -> bool {
    let base = crate::links::route(workspace, "");
    route
        .strip_prefix(&base)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?', '#']))
}
