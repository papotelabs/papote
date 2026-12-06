//! What a call to a plugin can fail with, and an image read from its folder: the types of the
//! [`super::PluginHost`] port's answers. A child of `plugin`, which re-exports them.

use crate::not_found::NotFoundReason;

/// An image a plugin's manifest declares (logo, screenshot, image of `about`), read for the
/// shell. `mime` comes from the extension, never from the file's content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// `image/png`, `image/jpeg`, `image/webp` or `image/svg+xml`.
    pub mime: &'static str,
    /// The file, at most the host's cap.
    pub bytes: Vec<u8>,
}

/// Why a call to a plugin did not give a result.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PluginError {
    /// No such plugin in the workspace, or no such tool or item; `reason` says which
    /// (`data.reason` of the `-32001` error).
    #[error("not found: {what}")]
    NotFound {
        /// What was not found.
        reason: NotFoundReason,
        /// It, for the message.
        what: String,
    },
    /// The plugin is failed, could not start, or exited during the call.
    #[error("plugin unavailable: {0}")]
    Unavailable(String),
    /// No answer in time.
    #[error("plugin timed out: {0}")]
    Timeout(String),
    /// The plugin answered with a JSON-RPC error.
    #[error("plugin error {code}: {message}")]
    Remote {
        /// Its code.
        code: i64,
        /// Its message.
        message: String,
        /// Its `data`, if it gave one: untrusted, the server bounds it before the shell sees it.
        data: Option<serde_json::Value>,
    },
    /// The plugin's answer did not fit the protocol.
    #[error("plugin protocol: {0}")]
    Protocol(String),
    /// The request itself is wrong (a bad handler name, a view not declared).
    #[error("invalid: {0}")]
    Invalid(String),
}

impl PluginError {
    /// A [`PluginError::NotFound`].
    pub fn not_found(reason: NotFoundReason, what: impl Into<String>) -> Self {
        PluginError::NotFound {
            reason,
            what: what.into(),
        }
    }
}

/// No plugin `plugin` here.
pub(super) fn unknown(plugin: &str) -> PluginError {
    PluginError::not_found(NotFoundReason::UnknownPlugin, format!("plugin {plugin}"))
}
