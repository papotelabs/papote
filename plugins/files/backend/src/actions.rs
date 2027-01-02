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
use crate::workspace::{NAME_MAX, Workspace, io_error, name_too_long, refuse_git};
use papote_plugin_sdk::Args;
use serde_json::{Value, json};

/// The `shell.menu` items of Files' row menu (`files.tree-row`) and of its editor tabs' menu
/// (`files.editor-tab`), by their manifest id.
pub const MENU_ITEMS: [&str; 12] = [
    "open",
    "new-file",
    "new-folder",
    "copy",
    "paste",
    "rename",
    "delete",
    "tab-close",
    "tab-close-others",
    "tab-close-right",
    "tab-save",
    "tab-reveal",
];
/// The `shell.command`s whose handler is `command.run`, by their manifest id.
pub const COMMANDS: [&str; 10] = [
    "quick-open",
    "search-files",
    "new-file",
    "new-folder",
    "go-to-symbol",
    "go-back",
    "go-forward",
    "format-document",
    "rename-symbol",
    "quick-fix",
];

/// A name the Explorer and a creating `write` refuse: one that cannot be a single entry on every
/// disk (a Windows device, an alternate data stream after `:`, a trailing dot or space).
pub fn check_name(rel: &str) -> Result<(), String> {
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
    // Only what no disk takes is refused here; a name within it that this disk refuses is told
    // as the same sentence by `io_error`.
    if let Some(s) = rel.split('/').find(|s| s.encode_utf16().count() > NAME_MAX) {
        return Err(name_too_long(s));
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
    ws.refuse_links(&t.rel, false, "nothing was created")?;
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
    ws.refuse_links(&t.rel, false, "nothing was created")?;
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
    // A link is moved as itself; the folders on the way, of both paths, must be real ones.
    ws.refuse_links(&from.rel, false, "nothing was renamed")?;
    ws.refuse_links(&to.rel, false, "nothing was renamed")?;
    let meta = std::fs::symlink_metadata(&from.abs).map_err(|e| io_error(&from.rel, &e))?;
    if from.rel == to.rel {
        return Ok(json!({ "from": from.rel, "to": to.rel, "dir": meta.is_dir() }));
    }
    if into_itself(ws, &from.rel, &to.rel) {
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

/// `file.copy { from, into }`: copies a file or a folder (whole) into the folder `into` (`""`:
/// the workspace folder), under its own name when that is free there, else `name copy.ext`,
/// `name copy 2.ext`… Never over an entry, never through a link (a link inside a folder refuses
/// the copy, and what was copied of it is taken back), never `.git`, never a folder into itself.
/// Answers `{ path, dir }`.
pub fn copy(ws: &Workspace, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["from", "into"], "this tool")?;
    let from = ws.resolve(args.string("from")?)?;
    let into = ws.resolve(args.string("into")?)?;
    if from.rel.is_empty() {
        return Err("the workspace folder itself cannot be copied here".into());
    }
    refuse_git(&from.rel)?;
    refuse_git(&into.rel)?;
    ws.refuse_links(&from.rel, true, "nothing was copied")?;
    ws.refuse_links(&into.rel, true, "nothing was copied")?;
    let meta = std::fs::symlink_metadata(&from.abs).map_err(|e| io_error(&from.rel, &e))?;
    if !into.abs.is_dir() {
        return Err(format!(
            "{}: not a folder, nothing was copied",
            if into.rel.is_empty() { "." } else { &into.rel }
        ));
    }
    let dir = meta.is_dir();
    if dir && (into.rel == from.rel || into.rel.starts_with(&format!("{}/", from.rel))) {
        return Err(format!("{} cannot be copied into itself", from.rel));
    }
    let name = from.rel.rsplit('/').next().unwrap_or(&from.rel);
    let mut first = 0;
    loop {
        let (to, at) = free_copy_name(ws, &into.rel, name, dir, first)?;
        check_name(&to.rel)?;
        // The destination is claimed with create-new semantics: a name taken since the check
        // above is skipped, never written over.
        let claimed = if dir {
            std::fs::create_dir(&to.abs).map(|()| None)
        } else {
            std::fs::OpenOptions::new().write(true).create_new(true).open(&to.abs).map(Some)
        };
        let file = match claimed {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                first = at + 1;
                continue;
            }
            Err(e) => return Err(io_error(&from.rel, &e)),
        };
        let done = match file {
            Some(mut out) => std::fs::File::open(&from.abs).and_then(|mut src| std::io::copy(&mut src, &mut out).map(|_| ())),
            None => copy_entries(&from.abs, &to.abs),
        };
        if let Err(e) = done {
            // Only what this copy made is taken back: `to` was claimed by it.
            let _ = if dir {
                std::fs::remove_dir_all(&to.abs)
            } else {
                std::fs::remove_file(&to.abs)
            };
            return Err(io_error(&from.rel, &e));
        }
        return Ok(json!({ "path": to.rel, "dir": dir }));
    }
}

/// Most numbered names tried for a copy (`name copy 999.ext`).
const MAX_COPY_NAMES: usize = 999;

/// The first free name for a copy of `name` in folder `into`: `name` itself, then `name copy`,
/// `name copy 2`… before the extension of a file (`a copy.rs`; `.env copy` for a dotfile).
/// Starts at the `first`th candidate and answers it with its number.
fn free_copy_name(ws: &Workspace, into: &str, name: &str, dir: bool, first: usize) -> Result<(crate::workspace::Target, usize), String> {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if !dir && i > 0 => name.split_at(i),
        _ => (name, ""),
    };
    let join = |n: &str| if into.is_empty() { n.to_owned() } else { format!("{into}/{n}") };
    for k in first..=MAX_COPY_NAMES {
        let candidate = match k {
            0 => name.to_owned(),
            1 => format!("{stem} copy{ext}"),
            k => format!("{stem} copy {k}{ext}"),
        };
        let t = ws.resolve(&join(&candidate))?;
        if std::fs::symlink_metadata(&t.abs).is_err() {
            return Ok((t, k));
        }
    }
    Err(format!(
        "{name}: too many copies in {}, nothing was copied",
        if into.is_empty() { "." } else { into }
    ))
}

/// Copies folder `from` to the new folder `to`, refusing any link inside it.
fn copy_tree(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir(to)?;
    copy_entries(from, to)
}

/// Copies what is in folder `from` into the existing folder `to`, refusing any link.
fn copy_entries(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_symlink() {
            return Err(std::io::Error::other(format!(
                "{} is a link: Files does not copy through a link; nothing was copied",
                entry.file_name().to_string_lossy()
            )));
        } else if kind.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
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
    // A link at the end is trashed itself; one on the way would reach what it points to.
    ws.refuse_links(&t.rel, false, "nothing was deleted")?;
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
/// Whether `to` is inside `from`: by name, or on a disk that ignores case, under another spelling
/// of it that names the same entry (`A` to `a/b`).
fn into_itself(ws: &Workspace, from: &str, to: &str) -> bool {
    let n = from.len();
    if !(to.len() > n && to.is_char_boundary(n) && to.as_bytes()[n] == b'/') {
        return false;
    }
    let prefix = &to[..n];
    prefix == from || (prefix.to_lowercase() == from.to_lowercase() && ws.root.join(prefix).exists() && same_entry(ws, from, prefix))
}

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
