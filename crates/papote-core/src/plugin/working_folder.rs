//! `conversation.workingFolder`: the core calls the plugin that fills the slot to make a
//! conversation's own working folder, and to find it again after a restart (wiki: Core slot
//! handlers, `conversation.workingFolder`).
//!
//! The filler of a workspace is the first plugin **added** to it whose manifest fills the slot
//! (as the owner of a `shell.link` scheme is). Its `handler` is a prefix: the core calls
//! `<handler>.create` and `<handler>.resolve`, and to end a conversation `<handler>.endPlan` and
//! `<handler>.end` ([`super::working_folder_end`]). What a plugin answers is data, checked here: a
//! `path` that is absolute, leaves the workspace folder or holds a control character makes the
//! call a failure, never a folder.
//!
//! Not built yet (a later part): `remove`, `release`, `status` and the filler's
//! `workingFolder.changed`.

use super::added::Found;
use super::names::PluginId;
use super::{PluginError, PluginHost};
use crate::conversation::WorkingFolder;
use crate::ids::{ConversationId, WorkspaceSlug};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

/// How long `<handler>.create` may take: longer than the host's handler timeout (15 s), since a
/// git worktree on a big repository is slow to make.
pub const CREATE_TIMEOUT: Duration = Duration::from_secs(60);

/// Longest `label` kept from a plugin's answer, in characters; longer is cut.
const MAX_LABEL: usize = 200;

/// Longest `details` kept from a plugin's answer, in characters; longer is cut.
const MAX_DETAILS: usize = 4_000;

/// Longest error text put on a `working-folder-failed` card, in characters.
pub const MAX_REASON: usize = 500;

/// The plugin filling the slot in a workspace, and the prefix of its methods.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filler {
    /// The plugin's id.
    pub plugin: PluginId,
    /// `handler` of its manifest entry: `<prefix>.create`, `<prefix>.resolve`.
    pub prefix: String,
}

impl Filler {
    pub(super) fn method(&self, name: &str) -> String {
        format!("{}.{name}", self.prefix)
    }
}

/// The filler among the plugins `added` to a workspace (in the order added), `None` when none
/// of them fills the slot.
pub fn filler(added: &[PluginId], found: &Found) -> Option<Filler> {
    added.iter().find_map(|id| filler_of(id, found))
}

/// `plugin` as a filler, when it is found and its manifest fills the slot.
pub fn filler_of(plugin: &PluginId, found: &Found) -> Option<Filler> {
    let entry = found
        .get(plugin.as_str())?
        .contribute
        .working_folder
        .first()?;
    Some(Filler {
        plugin: plugin.clone(),
        prefix: entry.handler.clone(),
    })
}

/// What `<handler>.resolve` said of a folder made before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved {
    /// It is there: its path and label now.
    Found {
        /// Relative to the workspace folder.
        path: String,
        /// The header text.
        label: String,
    },
    /// The folder no longer exists.
    Gone,
}

/// Asks `filler` to make the folder of `conversation`, titled `title`, in `workspace_folder`
/// (absolute). Under [`CREATE_TIMEOUT`]. A failure, or an answer the core refuses, is the
/// reason to show the person.
pub async fn create(
    host: &dyn PluginHost,
    workspace: &WorkspaceSlug,
    filler: &Filler,
    conversation: &ConversationId,
    title: &str,
    workspace_folder: &Path,
) -> Result<WorkingFolder, String> {
    let params = json!({
        "conversation": conversation,
        "title": title,
        "workspaceFolder": workspace_folder.display().to_string(),
    });
    let answer = host
        .call_handler_within(
            workspace,
            filler.plugin.as_str(),
            &filler.method("create"),
            params,
            CREATE_TIMEOUT,
        )
        .await
        .map_err(|e| reason_of(&e))?;
    let (path, label) = path_and_label(&answer)?;
    let details = match answer.get("details") {
        None | Some(Value::Null) => None,
        Some(Value::String(d)) if d.trim().is_empty() => None,
        Some(Value::String(d)) => Some(cut(d, MAX_DETAILS)),
        Some(_) => {
            return Err(format!(
                "{} answered a `details` that is not text",
                filler.plugin
            ));
        }
    };
    Ok(WorkingFolder {
        plugin: filler.plugin.to_string(),
        path,
        label,
        details,
    })
}

/// Asks `filler` whether the folder of `conversation`, saved as `path`, is still there, and
/// where. The saved `path` is sent so a filler needs no record of its own to find the folder.
pub async fn resolve(
    host: &dyn PluginHost,
    workspace: &WorkspaceSlug,
    filler: &Filler,
    conversation: &ConversationId,
    path: &str,
) -> Result<Resolved, String> {
    let answer = host
        .call_handler(
            workspace,
            filler.plugin.as_str(),
            &filler.method("resolve"),
            json!({ "conversation": conversation, "path": path }),
        )
        .await
        .map_err(|e| reason_of(&e))?;
    if answer.get("gone") == Some(&Value::Bool(true)) {
        return Ok(Resolved::Gone);
    }
    let (path, label) = path_and_label(&answer)?;
    Ok(Resolved::Found { path, label })
}

/// The checked `path` and `label` of a plugin's answer.
fn path_and_label(answer: &Value) -> Result<(String, String), String> {
    let text = |key: &str| match answer.get(key) {
        Some(Value::String(s)) => Ok(s.clone()),
        _ => Err(format!("the answer has no `{key}` text")),
    };
    let path = text("path")?;
    check_path(&path)?;
    let label = text("label")?;
    if label.trim().is_empty() {
        return Err("the answer's `label` is empty".into());
    }
    Ok((path, cut(label.trim(), MAX_LABEL)))
}

/// A working folder's `path`: relative to the workspace folder, `/`-separated, no drive or
/// root, no `.` or `..` or empty segment, no control character, no `\`.
///
/// Every segment, not only the first, must be a plain Windows file name: on Windows
/// `PathBuf::join` puts a segment holding a drive (`a/C:x`) in place of the whole path, so a
/// `:` anywhere would leave the workspace folder. Device names (`CON`, `nul.txt`), the
/// characters Windows refuses in a name, and a trailing `.` or space (which Windows trims to
/// another name) are refused with it, whatever the OS, so a path means the same folder
/// everywhere.
pub fn check_path(path: &str) -> Result<(), String> {
    let bad = |why: &str| Err(format!("the path {path:?} {why}"));
    if path.is_empty() {
        return bad("is empty");
    }
    if path.chars().any(char::is_control) {
        return bad("holds a control character");
    }
    if path.contains('\\') {
        return bad("holds a '\\': paths are '/'-separated");
    }
    if path.starts_with('/') || path.contains(':') {
        return bad(
            "names a root, a drive or a stream: it must be relative to the workspace folder",
        );
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return bad("has an empty, '.' or '..' segment");
        }
        if segment.contains(['<', '>', '"', '|', '?', '*']) {
            return bad("holds a character no file name may hold");
        }
        if segment.ends_with(['.', ' ']) {
            return bad("has a segment ending in '.' or a space");
        }
        if is_device_name(segment) {
            return bad("names a Windows device");
        }
    }
    Ok(())
}

/// Whether `segment` is a Windows device name (`CON`, `PRN`, `AUX`, `NUL`, `COM0`-`COM9`,
/// `LPT0`-`LPT9`, `CONIN$`, `CONOUT$`), whatever its case or extension: a folder by that name
/// would open the device instead.
fn is_device_name(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or(segment).trim_end();
    let upper = stem.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    let (Some(head), Some(tail)) = (upper.get(..3), upper.get(3..)) else {
        return false;
    };
    let mut digit = tail.chars();
    (head == "COM" || head == "LPT")
        && digit
            .next()
            .is_some_and(|c| c.is_ascii_digit() || "¹²³".contains(c))
        && digit.next().is_none()
}

/// The folder `path` names, below `workspace_folder`.
pub fn join(workspace_folder: &Path, path: &str) -> std::path::PathBuf {
    path.split('/')
        .fold(workspace_folder.to_path_buf(), |dir, s| dir.join(s))
}

/// The text of a failed call, for the card: the plugin's words, cut.
pub(super) fn reason_of(e: &PluginError) -> String {
    let text = match e {
        PluginError::Remote { message, .. } => message.clone(),
        other => other.to_string(),
    };
    cut(&text, MAX_REASON)
}

/// `text`, at most `max` characters.
pub(super) fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

#[cfg(test)]
#[path = "working_folder_tests.rs"]
mod tests;
