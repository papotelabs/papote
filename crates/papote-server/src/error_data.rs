//! The `data` of the structured errors, so the shell reads them through generated types
//! instead of guessing their shape (`bindings/`):
//!
//! - `-32001` (not found): [`NotFoundData`], on every method.
//! - `-32002` of `plugin.addPlan`, `plugin.add` and `plugin.remove` (a rule refused it):
//!   [`papote_core::plugin::added::ChangeRefusalData`]. Only `plugin.add` and `plugin.remove`
//!   hold the workspace's plugins while they change them, so `plugin.addPlan` never answers
//!   `-32003`.
//! - `-32602` of `workspace.create` when the name or the folder is at fault:
//!   [`WorkspaceCreateFieldData`].
//! - `-32002` of `workspace.delete` (a conversation in it has a turn in progress, or its folder
//!   could not be moved to the trash):
//!   [`WorkspaceDeleteRefusalData`].
//! - `-32002` of `conversation.end` (the filler refused, failed or timed out):
//!   [`papote_core::plugin::working_folder_end::EndRefusal`].
//! - `-32005` (plugin unavailable): [`PluginUnavailableData`].
//! - `-32006` (the plugin's handler answered with an error): [`PluginErrorData`].
//! - `-32008` (an experimental feature is off in Settings › Experimental): [`FeatureDisabledData`].
//!
//! Other errors carry no `data`, except `hello`'s mismatch (`HelloResult`).

use papote_core::experimental::ExperimentalFlag;
use papote_core::ids::ConversationId;
use papote_core::link::LinkField;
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

/// `data` of a `-32602` error of an `mcp.*` method or of the `link-mcp` card's answer, when
/// the field the value was refused for is known: the shell marks that field. Absent when it is
/// not (a malformed request, a rule that spans fields).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct InvalidFieldData {
    /// The form field refused: `id`, `name`, `url`, `headerName`, `secret`, `localAddress`,
    /// `callTimeoutSeconds` or `tools`.
    pub field: LinkField,
}

/// A field of the New workspace form that `workspace.create` refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum WorkspaceCreateField {
    /// The workspace's name: blank once trimmed.
    Name,
    /// Its folder: not an absolute path to an existing local folder.
    Folder,
}

/// `data` of a `-32602` error of `workspace.create` when the refusal is about one field: the
/// dialog shows the message under that field. When both are wrong, `name` is the one reported
/// (the form's first field). Absent when the field is not known (malformed params, another
/// failure).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceCreateFieldData {
    /// The field refused.
    pub field: WorkspaceCreateField,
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
    /// Its `data` (the Runner plugin's `{ reason }`), only when it is a JSON object of at most
    /// [`MAX_PLUGIN_DATA_BYTES`] serialised; otherwise absent. Untrusted, like everything a
    /// plugin sends: read the fields you know, ignore the rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "Record<string, unknown>", optional)]
    pub data: Option<serde_json::Map<String, serde_json::Value>>,
}

/// Largest `data` of a plugin's error that reaches the shell, serialised. A hostile plugin
/// could otherwise push megabytes through every failed call.
pub const MAX_PLUGIN_DATA_BYTES: usize = 4096;

/// A plugin error's `data` as the shell may receive it: an object within
/// [`MAX_PLUGIN_DATA_BYTES`], else `None` (dropped, the error still goes through).
pub(crate) fn bounded_plugin_data(
    data: Option<&serde_json::Value>,
) -> Option<serde_json::Map<String, serde_json::Value>> {
    let object = data?.as_object()?;
    let size = serde_json::to_vec(object).ok()?.len();
    (size <= MAX_PLUGIN_DATA_BYTES).then(|| object.clone())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rpc::RpcError;
    use papote_core::plugin::PluginError;
    use serde_json::json;

    fn remote(data: Option<serde_json::Value>) -> serde_json::Value {
        let error = RpcError::from(PluginError::Remote {
            code: -32000,
            message: "needs ok".into(),
            data,
        });
        error.data.expect("a -32006 error carries data")
    }

    #[test]
    fn an_end_refusal_and_a_failing_filler_reach_the_shell_as_their_codes() {
        use papote_core::engine::EngineError;
        use papote_core::plugin::working_folder_end::EndRefusal;
        let refused = RpcError::from(EngineError::EndRefused(EndRefusal {
            reason: "conflicts".into(),
            message: "src/a.rs".into(),
        }));
        assert_eq!(refused.code, -32002);
        assert_eq!(
            refused.data,
            Some(json!({ "reason": "conflicts", "message": "src/a.rs" }))
        );
        let failed = RpcError::from(EngineError::Plugin(PluginError::Timeout("x".into())));
        assert_eq!(failed.code, -32005);
        assert_eq!(failed.data, Some(json!({ "reason": "timeout" })));
    }

    #[test]
    fn a_handlers_data_object_reaches_the_shell() {
        let sent = remote(Some(json!({ "reason": "needs-ok" })));
        assert_eq!(
            sent,
            json!({ "code": -32000, "message": "needs ok", "data": { "reason": "needs-ok" } })
        );
    }

    #[test]
    fn no_data_is_left_out() {
        let sent = remote(None);
        assert_eq!(sent, json!({ "code": -32000, "message": "needs ok" }));
    }

    #[test]
    fn data_that_is_not_an_object_is_dropped() {
        for hostile in [json!("text"), json!([1]), json!(7), json!(null)] {
            assert!(remote(Some(hostile)).get("data").is_none());
        }
    }

    #[test]
    fn data_over_the_bound_is_dropped_and_the_error_survives() {
        let at = |len: usize| json!({ "k": "x".repeat(len) });
        // `{"k":""}` is 8 bytes of framing.
        let fits = at(MAX_PLUGIN_DATA_BYTES - 8);
        assert_eq!(
            serde_json::to_vec(&fits).map(|v| v.len()).ok(),
            Some(MAX_PLUGIN_DATA_BYTES)
        );
        assert_eq!(remote(Some(fits.clone()))["data"], fits);

        let sent = remote(Some(at(MAX_PLUGIN_DATA_BYTES - 7)));
        assert!(sent.get("data").is_none());
        assert_eq!(sent["code"], -32000);
        assert_eq!(sent["message"], "needs ok");
    }
}
