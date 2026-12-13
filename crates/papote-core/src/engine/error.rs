//! The engine's error: what a rule refused, or the store failed. The server maps each variant
//! to its JSON-RPC code.

use crate::ids::{ConversationId, WorkspaceSlug};
use crate::not_found::NotFoundReason;
use crate::store::StoreError;

/// A rule refused the action, or the store failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EngineError {
    /// No such record; `reason` says which kind (`data.reason` of the `-32001` error).
    #[error("not found: {what}")]
    NotFound {
        /// What was not found.
        reason: NotFoundReason,
        /// It, for the message.
        what: String,
    },
    /// The request breaks a rule of its own (bad answer, empty message).
    #[error("invalid: {0}")]
    Invalid(String),
    /// [`EngineError::Invalid`] for a field of an MCP link's form, which the shell marks
    /// (`data.field` of the `-32602` error).
    #[error("invalid: {message}")]
    InvalidField {
        /// The field refused.
        field: crate::link::LinkField,
        /// Why.
        message: String,
    },
    /// The request does not fit the current state (a turn is running, card already answered).
    #[error("conflict: {0}")]
    Conflict(String),
    /// The conversation is ended: reopen it first (`-32002`, `data.reason` `ended`).
    #[error("conflict: the conversation is ended; reopen it first")]
    Ended,
    /// A workspace cannot be deleted while a conversation in it has a turn running or waiting
    /// for a card (`workspace.delete`): those conversations, oldest first.
    #[error("conflict: a turn is in progress in {} conversation(s) of workspace {workspace}", conversations.len())]
    WorkspaceRunning {
        /// The workspace.
        workspace: WorkspaceSlug,
        /// Its conversations with a turn in progress.
        conversations: Vec<ConversationId>,
    },
    /// `workspace.delete` with its folder: the folder could not be moved to the trash, so the
    /// workspace was kept whole. The person may retry, or delete it without its folder.
    #[error(
        "conflict: the folder of workspace {workspace} could not be moved to the trash: {message}"
    )]
    FolderNotTrashed {
        /// The workspace.
        workspace: WorkspaceSlug,
        /// Why, as the trash said it.
        message: String,
    },
    /// The secret store is locked, so a secret the action needs cannot be read or written:
    /// `-32002` with `data.reason` `locked`, as the `mcp.*` and `secrets.*` methods answer, so
    /// the shell offers its usual unlock. Its words are the store's own.
    #[error("{}", crate::secret_store::SecretStoreError::Locked)]
    SecretStoreLocked,
    /// A plugin the engine called for the person failed (the filler's `endPlan`): answered as
    /// `plugin.call` answers it (`-32005`, or `-32006` with the plugin's own error).
    #[error(transparent)]
    Plugin(crate::plugin::PluginError),
    /// The filler's `end` refused, failed or timed out: the conversation is unchanged
    /// (`-32002` with the refusal as `data`).
    #[error("conflict: {}", .0.message)]
    EndRefused(crate::plugin::working_folder_end::EndRefusal),
    /// Another action on the same conversation is in progress; try again.
    #[error("busy: another action on this conversation is in progress")]
    Busy,
    /// The store failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// A model call the person asked for outside a turn (a compaction) failed: the
    /// provider's words, secrets already removed.
    #[error("the provider failed: {0}")]
    Provider(String),
}

impl From<crate::provider::ProviderError> for EngineError {
    fn from(e: crate::provider::ProviderError) -> Self {
        EngineError::Provider(e.message)
    }
}

impl EngineError {
    /// A [`EngineError::NotFound`].
    pub fn not_found(reason: NotFoundReason, what: impl Into<String>) -> Self {
        EngineError::NotFound {
            reason,
            what: what.into(),
        }
    }
}
