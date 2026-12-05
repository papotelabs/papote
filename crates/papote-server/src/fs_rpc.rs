//! The params, results and error data of `fs.list` and `fs.stat`, the file selector's
//! methods (wiki: File selector › The RPC). Their TypeScript twins are generated into
//! `bindings/`.

use crate::rpc::{RpcError, codes};
use papote_core::ids::WorkspaceSlug;
use papote_core::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Most entries `fs.list` answers; the rest are counted in `more`.
pub const MAX_ENTRIES: usize = 2000;

/// `fs.list` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct FsListParams {
    /// An absolute path in the server's form (`/` and `\` both accepted on Windows). Absent
    /// or `""`: the top (the drives, or `/`, in the shell's use; the granted folders in a
    /// plugin's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path: Option<String>,
    /// With `plugin`: the workspace whose grant of that plugin limits the call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub workspace: Option<WorkspaceSlug>,
    /// The plugin whose granted folders limit the call. Absent: the whole machine (the
    /// shell's own use).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub plugin: Option<String>,
    /// Include hidden entries (a name starting with `.`; on Windows also the hidden or system
    /// attribute). False when absent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub hidden: bool,
}

/// `fs.list` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FsListResult {
    /// What was listed, normalised (the form to show); `""` for the top.
    pub path: String,
    /// The folder above: `""` for the top, `null` at the top itself or at a plugin's only
    /// granted folder.
    pub parent: Option<String>,
    /// Folders first, then by name (case-insensitive); at most [`MAX_ENTRIES`]. At the top,
    /// each `name` is a whole path.
    pub entries: Vec<FsEntry>,
    /// How many entries were left out by the cap.
    pub more: u32,
    /// What the plugin may do here; always `write` in the shell's use (the OS still checks).
    pub access: FsAccess,
}

/// What an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum FsKind {
    /// A folder (in the shell's use, a link to one too).
    Folder,
    /// A file (in the shell's use, a link to one too).
    File,
    /// Anything else: a device, a broken link, and in a plugin's use every link.
    Other,
}

/// What the plugin may do in a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum FsAccess {
    /// List and read.
    Read,
    /// Also write.
    Write,
}

/// One entry of a folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FsEntry {
    /// Its name (a whole path at the top). A name that is not valid Unicode holds
    /// replacement characters.
    pub name: String,
    /// What it is.
    pub kind: FsKind,
    /// A symbolic link or a junction: followed for `kind` and `size` in the shell's use, never
    /// entered in a plugin's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub link: bool,
    /// Hidden (listed only when asked).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub hidden: bool,
    /// Bytes, for a file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub size: Option<u64>,
    /// Last modified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub modified: Option<Timestamp>,
}

/// `fs.stat` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct FsStatParams {
    /// An absolute path.
    pub path: String,
    /// As `fs.list`'s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub workspace: Option<WorkspaceSlug>,
    /// As `fs.list`'s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub plugin: Option<String>,
}

/// `fs.stat` result: one path checked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FsStatResult {
    /// The path, normalised.
    pub path: String,
    /// What it is.
    pub kind: FsKind,
    /// Bytes, for a file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub size: Option<u64>,
    /// Last modified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub modified: Option<Timestamp>,
    /// What the plugin may do there.
    pub access: FsAccess,
}

/// Why a path could not be listed or checked (`data.reason` of `-32007`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum FsErrorReason {
    /// The system refused.
    Denied,
    /// It does not exist (inside the scope).
    NotFound,
    /// A file where a folder was asked for.
    NotAFolder,
    /// Outside the plugin's granted folders, or through a link or a junction. The same
    /// whether the path exists or not.
    OutsideGrant,
    /// The plugin has no folder it may browse here.
    NoRoots,
    /// Another failure; `message` is the OS's text.
    Unreadable,
}

/// `data` of a `-32007` error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FsErrorData {
    /// Why.
    pub reason: FsErrorReason,
    /// The OS's message, for `unreadable`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub message: Option<String>,
}

impl FsErrorData {
    /// A failure without the OS's text.
    pub fn of(reason: FsErrorReason) -> Self {
        Self {
            reason,
            message: None,
        }
    }

    /// The failure an IO error means. `NotADirectory` (a file in the middle of the path) reads
    /// as `not-found`: the folder asked for is not there.
    pub fn io(e: &std::io::Error) -> Self {
        use std::io::ErrorKind::*;
        match e.kind() {
            NotFound | NotADirectory => Self::of(FsErrorReason::NotFound),
            PermissionDenied => Self::of(FsErrorReason::Denied),
            _ => Self {
                reason: FsErrorReason::Unreadable,
                message: Some(e.to_string()),
            },
        }
    }
}

impl From<FsErrorData> for RpcError {
    fn from(d: FsErrorData) -> Self {
        let message = match (&d.reason, &d.message) {
            (_, Some(m)) => m.clone(),
            (FsErrorReason::Denied, _) => "the system refused".into(),
            (FsErrorReason::NotFound, _) => "no such file or folder".into(),
            (FsErrorReason::NotAFolder, _) => "not a folder".into(),
            (FsErrorReason::OutsideGrant, _) => "outside the plugin's granted folders".into(),
            (FsErrorReason::NoRoots, _) => "the plugin has no folder it may browse".into(),
            (FsErrorReason::Unreadable, _) => "cannot be read".into(),
        };
        RpcError {
            code: codes::FS_REFUSED,
            message,
            data: crate::error_data::data(&d),
        }
    }
}
