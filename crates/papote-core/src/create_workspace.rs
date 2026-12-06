//! `papote.create_workspace`: the Assistant of a conversation outside any workspace makes a
//! workspace and moves the conversation into it, at once (no card). Schema, checks, the folder
//! plan and the result texts; the engine applies them (`engine/create_workspace.rs`), and the
//! folder itself is made, checked or cloned through [`WorkspaceFolders`], which the server
//! implements (the core does no IO).
//!
//! The folder is one of three kinds: `new` (an empty folder, by default `<root>/<slug>` where
//! `<root>` is the instance-wide "New workspaces go in" setting), `open` (an existing folder the
//! person named) and `clone` (a git repository, into `<root>/<slug>` by default).

use crate::ids::WorkspaceSlug;
use crate::plugin::granted_roots::is_network_path;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

/// Dotted name of the tool.
pub const CREATE_WORKSPACE: &str = "papote.create_workspace";

/// Description of `papote.create_workspace`.
pub const CREATE_WORKSPACE_DESCRIPTION: &str = "Create a workspace for the person and move this \
conversation into it, at once (no card). A workspace gives the conversation a folder, plugins \
and their tools. `folder.kind`: `new` makes an empty folder (in the person's folder for new \
workspaces unless `path` names one); `open` uses an existing folder the person named (`path`, \
absolute); `clone` clones a git repository (`url`), only when the person gave a repository or \
asked to clone one. The result names the workspace; its plugins are offered from your next step.";

/// Most characters of a workspace name given to the tool.
pub const NAME_MAX: usize = 80;
/// Most characters of a repository URL.
pub const URL_MAX: usize = 2048;

/// The error result when git is not on this computer.
pub const GIT_MISSING: &str = "git is not installed on this computer, so the repository cannot \
be cloned. Tell the person: they can install git (https://git-scm.com) and ask again, or choose \
a new empty folder or an existing folder instead.";

/// The `inputSchema` of `papote.create_workspace`.
pub fn create_workspace_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["name", "folder"],
        "properties": {
            "name": { "type": "string", "minLength": 1, "maxLength": NAME_MAX,
                "description": "The workspace's name, as the person would say it." },
            "folder": {
                "type": "object",
                "additionalProperties": false,
                "required": ["kind"],
                "properties": {
                    "kind": { "type": "string", "enum": ["new", "open", "clone"] },
                    "path": { "type": "string", "minLength": 1,
                        "description": "An absolute folder path. Required for `open`; for \
    `new` and `clone`, where to put it instead of the default place." },
                    "url": { "type": "string", "minLength": 1, "maxLength": URL_MAX,
                        "description": "For `clone` only: the repository's URL (https, ssh \
    or git@host:path)." }
                }
            }
        }
    })
}

/// The folder the call asks for, as given.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum FolderChoice {
    /// An empty folder, made now.
    New {
        /// Where, instead of `<root>/<slug>`.
        #[serde(default)]
        path: Option<String>,
    },
    /// An existing folder.
    Open {
        /// The folder, absolute.
        path: String,
    },
    /// A git repository cloned now.
    Clone {
        /// The repository.
        url: String,
        /// Where, instead of `<root>/<slug>`.
        #[serde(default)]
        path: Option<String>,
    },
}

impl FolderChoice {
    /// Whether the folder lands in the default place, so the "New workspaces go in" setting
    /// must be read.
    pub fn needs_root(&self) -> bool {
        matches!(
            self,
            FolderChoice::New { path: None } | FolderChoice::Clone { path: None, .. }
        )
    }
}

/// A `papote.create_workspace` call, checked.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateWorkspaceCall {
    /// The name, trimmed, 1 to [`NAME_MAX`] characters.
    pub name: String,
    /// The folder.
    pub folder: FolderChoice,
}

/// Parses and checks a call: the name trimmed and within bounds, the URL of a clone safe to
/// hand to git. Errors are the result text for the model.
pub fn parse_create_workspace(input: &Value) -> Result<CreateWorkspaceCall, String> {
    let mut call: CreateWorkspaceCall =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    call.name = call.name.trim().to_owned();
    let len = call.name.chars().count();
    if len == 0 || len > NAME_MAX || call.name.contains(['\n', '\r']) {
        return Err(format!(
            "invalid params: name must be one line of 1 to {NAME_MAX} characters"
        ));
    }
    if let FolderChoice::Clone { url, .. } = &mut call.folder {
        *url = url.trim().to_owned();
        check_url(url)?;
    }
    Ok(call)
}

/// A repository URL git may be given: one line without spaces, not read as an option (`-…`),
/// and of a remote transport: `https://`, `http://`, `ssh://`, `git://`, or the scp form
/// `user@host:path`. Local paths, `file://` and `ext::` (which runs a command) are refused.
pub fn check_url(url: &str) -> Result<(), String> {
    let bad = |why: &str| Err(format!("invalid params: url {why}"));
    if url.is_empty() || url.chars().count() > URL_MAX {
        return bad(&format!("must be 1 to {URL_MAX} characters"));
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return bad("must not hold spaces or control characters");
    }
    if url.starts_with('-') {
        return bad("must not start with '-'");
    }
    let lower = url.to_ascii_lowercase();
    let schemed = ["https://", "http://", "ssh://", "git://"]
        .iter()
        .any(|s| lower.starts_with(s) && lower.len() > s.len());
    if schemed || is_scp_like(url) {
        return Ok(());
    }
    bad("must be a remote repository: https://…, ssh://…, git://… or user@host:path")
}

/// `user@host:path`, with no `/` before the `:` (else git reads it as a local path) and no
/// `::` (a transport helper such as `ext::`).
fn is_scp_like(url: &str) -> bool {
    let Some(colon) = url.find(':') else {
        return false;
    };
    let (head, rest) = url.split_at(colon);
    let Some(at) = head.find('@') else {
        return false;
    };
    at > 0 && at + 1 < head.len() && !head.contains('/') && rest.len() > 1 && !url.contains("::")
}

/// What the server is asked to make or check, the path resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderPlan {
    /// Make an empty folder at `path` (refused when it exists and is not empty).
    New {
        /// Absolute.
        path: String,
    },
    /// Check that `path` is an existing folder.
    Open {
        /// Absolute.
        path: String,
    },
    /// Clone `url` into `path` (refused when it exists and is not empty).
    Clone {
        /// Checked by [`check_url`].
        url: String,
        /// Absolute.
        path: String,
    },
}

/// The folder a call gets: the path given, or `<root>/<slug>` for `new` and `clone` without
/// one. A path must be absolute and not a network (UNC) path; `root` is needed only when
/// [`FolderChoice::needs_root`], and its absence is said.
pub fn plan_folder(
    choice: &FolderChoice,
    root: Option<&str>,
    slug: &WorkspaceSlug,
) -> Result<FolderPlan, String> {
    let place = |given: &Option<String>| -> Result<String, String> {
        match given {
            Some(path) => checked_path(path),
            None => {
                let root = root.ok_or(
                    "no folder for new workspaces is known on this computer: give folder.path",
                )?;
                let root = checked_path(root)?;
                Ok(Path::new(&root).join(slug.as_str()).display().to_string())
            }
        }
    };
    Ok(match choice {
        FolderChoice::New { path } => FolderPlan::New { path: place(path)? },
        FolderChoice::Open { path } => FolderPlan::Open {
            path: checked_path(path)?,
        },
        FolderChoice::Clone { url, path } => FolderPlan::Clone {
            url: url.clone(),
            path: place(path)?,
        },
    })
}

/// `path` trimmed, refused when empty, relative or a network path (touching one makes
/// Windows send the person's credentials to that host).
fn checked_path(path: &str) -> Result<String, String> {
    let path = path.trim();
    if path.is_empty() {
        return Err("invalid params: folder.path must not be empty".into());
    }
    if is_network_path(path) {
        return Err(format!(
            "folder {path:?} is a network (UNC) path, which is not accepted"
        ));
    }
    if !Path::new(path).is_absolute() {
        return Err(format!("folder {path:?} is not an absolute path"));
    }
    Ok(path.to_owned())
}

/// What to undo when the workspace could not be recorded after its folder was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cleanup {
    /// Nothing: the folder was there before (`open`).
    Keep,
    /// Remove the folder: it was made for this call.
    Remove,
    /// Empty the folder: it was there, empty, before this call.
    Empty,
}

/// A folder made or checked by [`WorkspaceFolders::make`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MadeFolder {
    /// The folder, as the workspace records it.
    pub path: String,
    /// How [`WorkspaceFolders::discard`] undoes it.
    pub cleanup: Cleanup,
}

/// Why a folder could not be made, checked or cloned; the text is the tool's error result.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FolderError {
    /// The path does not fit (not a folder, not empty, cannot be read).
    #[error("{0}")]
    Refused(String),
    /// A clone was asked and git is not on `PATH`.
    #[error("{GIT_MISSING}")]
    GitMissing,
    /// Making the folder or the clone failed (git's words, a timeout, the disk); nothing of it
    /// was left behind.
    #[error("{0}")]
    Failed(String),
}

/// The server's side of the tool: where new workspaces go, and the folder work on the disk.
#[async_trait]
pub trait WorkspaceFolders: Send + Sync {
    /// The "New workspaces go in" folder now (the setting, else the person's home folder and
    /// `Papote`); `None` when neither is known.
    async fn root(&self) -> Option<String>;
    /// Makes, checks or clones `plan`'s folder. A failure leaves nothing behind: a folder made
    /// for it, or a half-done clone, is removed.
    async fn make(&self, plan: &FolderPlan) -> Result<MadeFolder, FolderError>;
    /// Undoes `made` as its [`Cleanup`] says (the workspace could not be recorded). Best
    /// effort: a failure is the server's to log.
    async fn discard(&self, made: &MadeFolder);
    /// Moves the workspace folder at `path` to the system trash (`workspace.delete` with
    /// `deleteFolder`). Never deletes for good: where the trash refuses (a network drive, no
    /// trash on the volume) the folder stays and the error says why. A folder no longer there
    /// is done.
    async fn trash(&self, path: &str) -> Result<(), FolderError>;
}

/// No folder work: every call is refused (an engine not wired to a server, most tests).
#[derive(Debug, Default, Clone, Copy)]
pub struct NoWorkspaceFolders;

#[async_trait]
impl WorkspaceFolders for NoWorkspaceFolders {
    async fn root(&self) -> Option<String> {
        None
    }

    async fn make(&self, _plan: &FolderPlan) -> Result<MadeFolder, FolderError> {
        Err(FolderError::Failed(
            "workspaces cannot be created here: this server has no folder access".into(),
        ))
    }

    async fn discard(&self, _made: &MadeFolder) {}

    async fn trash(&self, _path: &str) -> Result<(), FolderError> {
        Err(FolderError::Failed(
            "the folder cannot be moved to the trash here: this server has no folder access".into(),
        ))
    }
}

/// The result text: the workspace's name, slug, folder and link, and what comes next.
pub fn created(name: &str, slug: &WorkspaceSlug, folder: &str, cloned: Option<&str>) -> String {
    let made = match cloned {
        Some(url) => format!("Cloned {url} into {folder}"),
        None => format!("Folder: {folder}"),
    };
    format!(
        "Created the workspace \"{name}\" (slug {slug}, address /w/{slug}) and moved this \
conversation into it. {made}. From your next step you work in it: it has no plugins yet, so \
find the ones the request needs with papote__search_plugins, then propose each with \
papote__propose_plugin by the id the search gave; never guess an id. Most workspaces also \
benefit from the Dashboard, so find it the same way and propose it too, even if the request \
did not mention one, with the reason that it gives the workspace an overview at a glance; \
propose it only once. When the person adds it, set up its first dashboard with its own tools \
(create it, then add the panels that suit what this workspace is for); if they decline, work \
without it."
    )
}

#[cfg(test)]
#[path = "create_workspace_tests.rs"]
mod tests;
