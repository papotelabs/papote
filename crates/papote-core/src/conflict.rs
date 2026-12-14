//! What a conflict refused, so the shell can tell a case apart without reading the message:
//! `data.reason` of the `-32002` error, for the conflicts that have one.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Why an action does not fit the conversation's state. Only the cases the shell acts on have
/// one; any other conflict has no `data`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ConflictReason {
    /// The conversation is ended: it takes no message nor image until it is reopened
    /// (`conversation.send`, `attachment.add`).
    Ended,
    /// The automation is not the one the panel showed when the person approved it
    /// (`automation.approve`, `automation.runNow`): the panel reads the state again.
    ChangedSinceShown,
}

/// `data` of a `-32002` error that names its reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConflictData {
    /// Which conflict.
    pub reason: ConflictReason,
}
