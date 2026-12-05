//! A tool call and a handler call on a plugin's backend, each sent for its caller when it has
//! one ([`crate::callers`]): the engine's tool call for its conversation, a view's call for the
//! person when the manifest marks that view `actsForPerson`. What the plugin asks of the core
//! while serving it may then act for that caller (its browser page, Browser plugin decisions 14
//! and 16); a call without one acts for no one.

use crate::callers::Caller;
use crate::host::{Host, lock};
use crate::lifecycle::InUse;
use papote_core::history::STOPPED;
use papote_core::ids::WorkspaceSlug;
use papote_core::not_found::NotFoundReason;
use papote_core::plugin::PluginError;
use papote_core::plugin::mcp::{ToolOutcome, tool_outcome};
use papote_core::plugin::names::{PluginId, check_handler, tool_wire_name};
use papote_core::plugin::view_ref::ViewRef;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::atomic::Ordering;

/// Key of the conversation's working folder in a `tools/call`'s `_meta` (wiki: Agent protocol,
/// Context on every tool call).
pub const WORKING_FOLDER_META: &str = "papote/workingFolder";

/// The params of MCP `tools/call`: the bare tool name and its arguments, and `_meta` with the
/// working folder when there is one.
fn tool_params(tool: &str, input: &Value, folder: Option<&Path>) -> Value {
    let mut params = json!({ "name": tool, "arguments": input });
    if let Some(folder) = folder {
        params["_meta"] = json!({ WORKING_FOLDER_META: folder.display().to_string() });
    }
    params
}

/// A `plugin.call` from a view, naming the view the shell says made it (`None`: it named none).
pub(crate) struct ViewCall<'a>(pub Option<&'a ViewRef>);

impl Host {
    /// MCP `tools/call` of the bare `tool` of `plugin`, for `caller`. `folder` is the
    /// conversation's working folder; `None` (a call no conversation made): the workspace's
    /// folder, when it has one. It is set as `params._meta["papote/workingFolder"]`.
    pub(crate) async fn tool_call(
        &self,
        caller: Option<Caller>,
        folder: Option<&Path>,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        tool: &str,
        input: &Value,
    ) -> Result<ToolOutcome, PluginError> {
        let slot = self.inner.slot(ws, plugin.as_str())?;
        let _in_use = InUse::of(&slot);
        let client = self.inner.ensure_running(&slot).await?;
        let wire = tool_wire_name(plugin, tool);
        let offered = lock(&slot.state)
            .tools
            .as_ref()
            .is_some_and(|tools| tools.iter().any(|t| t.name == wire));
        if !offered {
            return Err(PluginError::not_found(
                NotFoundReason::Undeclared,
                format!("tool {plugin}.{tool}"),
            ));
        }
        let folder = match folder {
            Some(folder) => Some(folder.to_path_buf()),
            None => lock(&self.inner.folders).get(ws).cloned(),
        };
        let params = tool_params(tool, input, folder.as_deref());
        let locked_before = slot.locked_reads.load(Ordering::SeqCst);
        let timeout = self.inner.timeouts.tool;
        // Dropped by the engine only when the person stops the turn.
        let result = match caller {
            Some(caller) => {
                client
                    .call_for(caller, "tools/call", params, timeout, Some(STOPPED))
                    .await
            }
            None => {
                client
                    .call_cancellable("tools/call", params, timeout, STOPPED)
                    .await
            }
        }?;
        let (mut outcome, fault) = tool_outcome(&result);
        // Read from the host's count, never from what the plugin says.
        outcome.secret_store_locked =
            outcome.is_error && slot.locked_reads.load(Ordering::SeqCst) > locked_before;
        if let Some(fault) = fault {
            eprintln!("papote-server: plugin {plugin}: {tool}: {fault}");
        }
        Ok(outcome)
    }

    /// `handler` on `plugin`'s backend with `args` (an object, or `null` for `{}`), made by the
    /// core (`from` is `None`) or by a view's `plugin.call`. A view the plugin's manifest does
    /// not declare is refused before the process is started.
    pub(crate) async fn handler_call(
        &self,
        from: Option<ViewCall<'_>>,
        ws: &WorkspaceSlug,
        plugin: &str,
        handler: &str,
        args: Value,
    ) -> Result<Value, PluginError> {
        let timeout = self.inner.timeouts.handler;
        self.handler_call_within(from, ws, plugin, handler, args, timeout)
            .await
    }

    /// [`Host::handler_call`] under `timeout` instead of the host's handler timeout.
    pub(crate) async fn handler_call_within(
        &self,
        from: Option<ViewCall<'_>>,
        ws: &WorkspaceSlug,
        plugin: &str,
        handler: &str,
        args: Value,
        timeout: std::time::Duration,
    ) -> Result<Value, PluginError> {
        check_handler(handler).map_err(PluginError::Invalid)?;
        let args = match args {
            Value::Null => json!({}),
            v @ Value::Object(_) => v,
            _ => return Err(PluginError::Invalid("`args` must be an object".into())),
        };
        let slot = self.inner.slot(ws, plugin)?;
        let caller = from
            .map(|ViewCall(view)| Caller::of_view(&slot.manifest.contribute, view))
            .transpose()
            .map_err(|why| PluginError::Invalid(format!("plugin {plugin}: {why}")))?;
        let _in_use = InUse::of(&slot);
        let client = self.inner.ensure_running(&slot).await?;
        match caller {
            Some(caller) => client.call_for(caller, handler, args, timeout, None).await,
            None => client.call(handler, args, timeout).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn a_tool_call_carries_the_working_folder_in_meta() {
        let folder = PathBuf::from("ws").join(".papote").join("work");
        let params = tool_params("roll", &json!({ "n": 2 }), Some(&folder));
        assert_eq!(params["name"], "roll");
        assert_eq!(params["arguments"], json!({ "n": 2 }));
        assert_eq!(
            params["_meta"],
            json!({ "papote/workingFolder": folder.display().to_string() })
        );
        // Without a folder, no `_meta` at all.
        assert_eq!(
            tool_params("roll", &json!({}), None),
            json!({ "name": "roll", "arguments": {} })
        );
    }
}
