//! The `data` of the structured errors, so the shell reads them through generated types
//! instead of guessing their shape (`bindings/`):
//!
//! - `-32001` (not found): [`NotFoundData`], on every method.
//! - `-32002` of `plugin.addPlan`, `plugin.add` and `plugin.remove` (a rule refused it):
//!   [`papote_core::plugin::added::ChangeRefusalData`]. Only `plugin.add` and `plugin.remove`
//!   hold the workspace's plugins while they change them, so `plugin.addPlan` never answers
//!   `-32003`.
//! - `-32002` of `workspace.delete` (a conversation in it has a turn in progress, or its folder
//!   could not be moved to the trash):
//!   [`WorkspaceDeleteRefusalData`].
//! - `-32005` (plugin unavailable): [`PluginUnavailableData`].
//! - `-32006` (the plugin's handler answered with an error): [`PluginErrorData`].
//! - `-32008` (an experimental feature is off in Settings › Experimental): [`FeatureDisabledData`].
//!
//! Other errors carry no `data`, except `hello`'s mismatch (`HelloResult`).

use papote_core::experimental::ExperimentalFlag;
use papote_core::ids::ConversationId;
use papote_core::not_found::NotFoundReason;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// `data` of a `-32001` error: what was not found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NotFoundData {
    /// Which kind of thing.
    pub reason: NotFoundReason,
}

/// Why a plugin could not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum UnavailableReason {
    /// It is failed, could not start, exited during the call, or its manifest was refused.
    Unavailable,
    /// No answer in time.
    Timeout,
    /// Its answer did not fit the protocol.
    Protocol,
}

/// `data` of a `-32005` error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginUnavailableData {
    /// Why.
    pub reason: UnavailableReason,
}

/// `data` of a `-32006` error: the JSON-RPC error the plugin's handler answered with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginErrorData {
    /// Its code, as the plugin gave it.
    #[ts(type = "number")]
    pub code: i64,
    /// Its message, as the plugin gave it: display it as text, never as markup.
    pub message: String,
}

/// `data` of a `-32002` error of `workspace.delete`: why the workspace was not deleted. Tagged
/// by `reason`, as [`papote_core::plugin::added::ChangeRefusalData`] is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "reason", rename_all = "kebab-case")]
#[ts(export)]
pub enum WorkspaceDeleteRefusalData {
    /// A conversation in it has a turn running or waiting for a card: stop it or answer it,
    /// then delete again.
    Running {
        /// Those conversations, oldest first.
        conversations: Vec<ConversationId>,
    },
    /// `deleteFolder` was asked and the folder could not be moved to the trash (a network
    /// drive has none, a file in it is in use): nothing was deleted. Retry, or delete without
    /// the folder.
    Folder {
        /// Why, as the trash said it: display it as text.
        message: String,
    },
}

/// `data` of a `-32008` error: the method belongs to an experimental feature that is off
/// (Settings › Experimental). Nothing was done; it works once the flag is turned on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FeatureDisabledData {
    /// The flag that would allow it.
    pub flag: ExperimentalFlag,
}

/// `value` as an error's `data`; `None` if it cannot be serialized (never, for these types).
pub(crate) fn data(value: &impl Serialize) -> Option<serde_json::Value> {
    serde_json::to_value(value).ok()
}
