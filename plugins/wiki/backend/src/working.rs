//! Where a tool call works (wiki: Wiki plugin › Worktrees). The core names, on every tool call,
//! the caller's working folder in `_meta["papote/workingFolder"]` (its own Git worktree, else the
//! workspace folder) and the workspace folder in `_meta["papote/workspaceFolder"]`, both absolute
//! host paths displayed alike. The component reaches the workspace folder only as its root, so the
//! working folder is placed within the workspace folder from those two strings ([`place`]) and the
//! tool's [`Layout`] is made at `<root>/<that path>`. Anything unsafe is refused, never replaced by
//! the workspace folder: a folder outside the workspace, a missing workspace folder, a path that
//! climbs or goes through a link, a folder that is gone, a state folder outside the grant.
//! Nothing an agent writes is read for it: only the core's `_meta`.

use std::path::Path;

use papote_plugin_sdk::folders::names_within;
use papote_plugin_sdk::{WORKING_FOLDER_META, WORKSPACE_FOLDER_META};
use serde_json::Value;

use crate::layout::Layout;

/// Where a call's working folder is in the workspace folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Place {
    /// The workspace folder itself.
    Workspace,
    /// A folder strictly inside it: its names.
    Inside(Vec<String>),
}

/// Where the working folder `working` is in the workspace folder `workspace`, as the SDK's
/// [`names_within`] places it. Refused besides: a name no folder of the wiki's has.
pub(crate) fn place(workspace: &str, working: &str) -> Result<Place, String> {
    let Some(rest) = names_within(workspace, working)? else {
        return Ok(Place::Workspace);
    };
    if let Some(name) = rest.iter().find(|n| n.chars().any(|c| c == ':' || c == '\\' || c.is_control())) {
        return Err(format!(
            "the working folder {working} holds the name {name:?}, which is not a plain folder name"
        ));
    }
    Ok(Place::Inside(rest))
}

/// A meta value as a path: `None` when absent, an error when it is not a text.
fn meta_path<'a>(meta: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    match &meta[key] {
        Value::Null => Ok(None),
        Value::String(text) if text.trim().is_empty() => Ok(None),
        Value::String(text) => Ok(Some(text)),
        _ => Err(format!("the call's {key} is not a path")),
    }
}

/// The wiki a call works on, when it is not the workspace's: `None` for the workspace folder (no
/// working folder named, or the workspace folder itself), else the layout of the Folder setting
/// `folder` in the working folder. `root` is the workspace folder as the component reaches it and
/// `grant` the one folder it may use, `<root>/.papote`.
pub(crate) fn layout_for(root: &Path, grant: &Path, folder: &str, meta: &Value) -> Result<Option<Layout>, String> {
    let Some(working) = meta_path(meta, WORKING_FOLDER_META)? else {
        return Ok(None);
    };
    let workspace = meta_path(meta, WORKSPACE_FOLDER_META)?
        .ok_or_else(|| format!("the call works in {working} but did not say where the workspace folder is, so the wiki cannot tell where that is in it"))?;
    let names = match place(workspace, working)? {
        Place::Workspace => return Ok(None),
        Place::Inside(names) => names,
    };
    let dir = names.iter().fold(root.to_path_buf(), |path, name| path.join(name));
    let layout = Layout::new(&dir, folder)?;
    if !layout.state().starts_with(grant) {
        return Err(format!(
            "the working folder {working} is outside .papote, the only folder the Wiki plugin may read and write, \
             so its wiki cannot be kept there"
        ));
    }
    // Every folder below the granted one must be a real folder, not a link that leads elsewhere.
    let mut path = root.to_path_buf();
    for (index, name) in names.iter().enumerate() {
        path.push(name);
        if index == 0 {
            continue; // `.papote`, the grant itself
        }
        let meta =
            std::fs::symlink_metadata(&path).map_err(|error| format!("the working folder {working} cannot be used, it may have been removed: {error}"))?;
        if meta.file_type().is_symlink() {
            return Err(format!(
                "the working folder {working} goes through a link ({name}), which the wiki does not follow"
            ));
        }
        if !meta.is_dir() {
            return Err(format!("the working folder {working} is not a folder"));
        }
    }
    Ok(Some(layout))
}
