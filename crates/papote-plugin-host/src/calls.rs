//! A tool call and a handler call on a plugin's backend, each sent for its caller when it has
//! one ([`crate::callers`]): the engine's tool call for its conversation, a view's call for the
//! person when the manifest marks that view `actsForPerson`. What the plugin asks of the core
//! while serving it may then act for that caller (its browser page, Browser plugin decisions 14
//! and 16); a call without one acts for no one.

use crate::callers::Caller;
use crate::client_progress::ProgressWait;
use crate::host::{Host, lock};
use crate::lifecycle::InUse;
use crate::workspace_meta::{WORKSPACE_META, tool_meta};
use papote_core::history::STOPPED;
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::not_found::NotFoundReason;
use papote_core::plugin::handler_limit::with_limit;
use papote_core::plugin::handler_progress::ProgressSink;
use papote_core::plugin::manifest::BackendKind;
use papote_core::plugin::mcp::{ToolOutcome, tool_outcome};
use papote_core::plugin::names::{PluginId, check_handler, tool_wire_name};
use papote_core::plugin::view_ref::ViewRef;
use papote_core::plugin::{ConversationRef, PluginError};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// Key of the conversation's working folder in a `tools/call`'s `_meta` (wiki: Agent protocol,
/// Context on every tool call).
pub const WORKING_FOLDER_META: &str = "papote/workingFolder";

/// Key of the workspace's folder, absolute, in a `tools/call`'s `_meta`, left out when the
/// workspace has none (wiki: Agent protocol, Context on every tool call). Set by the host from
/// the folder it knows, so a plugin can tell whether [`WORKING_FOLDER_META`] is inside the
/// workspace (a worktree under it) and make it relative, without keeping what `initialize` said.
pub const WORKSPACE_FOLDER_META: &str = "papote/workspaceFolder";

/// Key of the calling conversation (`{ id, title }`) in a `tools/call`'s `_meta`.
pub const CONVERSATION_META: &str = "papote/conversation";

/// Key, in a handler call's `params._meta`, saying the call comes from a view the manifest
/// marks `actsForPerson`: the person clicked. Set by the host only, and only `true`, so a
/// handler that records the person's approval (the Runner's `allow`) can refuse any other
/// caller. A view's own `_meta` never reaches the plugin under the host's `papote/` keys.
pub const ACTS_FOR_PERSON_META: &str = "papote/actsForPerson";

/// The prefix of the keys of `_meta` that only the host writes.
const HOST_META_PREFIX: &str = "papote/";

/// Longest title sent, in characters: the plugin only displays it, so a long one is cut.
const TITLE_MAX_CHARS: usize = 200;

/// The params of MCP `tools/call`: the bare tool name and its arguments, and `_meta` with the
/// workspace (`workspace`: its slug and name; [`crate::workspace_meta`]), and the working folder,
/// the workspace's folder (`workspace_folder`) and the calling conversation when there are any.
fn tool_params(
    tool: &str,
    input: &Value,
    folder: Option<&Path>,
    workspace_folder: Option<&Path>,
    conversation: Option<ConversationRef<'_>>,
    workspace: Option<(&WorkspaceSlug, &str)>,
) -> Value {
    let mut params = json!({ "name": tool, "arguments": input });
    let mut meta = serde_json::Map::new();
    if let Some((ws, name)) = workspace {
        meta.insert(WORKSPACE_META.into(), tool_meta(ws, name));
    }
    if let Some(folder) = folder {
        meta.insert(
            WORKING_FOLDER_META.into(),
            folder.display().to_string().into(),
        );
    }
    if let Some(root) = workspace_folder {
        meta.insert(
            WORKSPACE_FOLDER_META.into(),
            root.display().to_string().into(),
        );
    }
    if let Some(conv) = conversation {
        let title: String = conv.title.chars().take(TITLE_MAX_CHARS).collect();
        meta.insert(
            CONVERSATION_META.into(),
            json!({ "id": conv.id.as_str(), "title": title }),
        );
    }
    if !meta.is_empty() {
        params["_meta"] = Value::Object(meta);
    }
    params
}

/// A handler call's params: `args` (an object) with every `papote/…` key of its `_meta` taken
/// out, since a view writes its `args` and none of them is the host's word, then
/// [`ACTS_FOR_PERSON_META`] set when `caller` is the person, and the call's `limit` when it
/// has one ([`papote_core::plugin::handler_limit`]: a runner's, which takes it out before its
/// component reads the params). An emptied `_meta` is dropped.
fn handler_params(mut args: Value, caller: Option<&Caller>, limit: Option<Duration>) -> Value {
    if let Some(meta) = args.get_mut("_meta").and_then(Value::as_object_mut) {
        meta.retain(|key, _| !key.starts_with(HOST_META_PREFIX));
        if meta.is_empty()
            && let Some(args) = args.as_object_mut()
        {
            args.remove("_meta");
        }
    }
    if matches!(caller, Some(Caller::Person))
        && let Some(object) = args.as_object_mut()
    {
        let meta = object.entry("_meta").or_insert_with(|| json!({}));
        match meta.as_object_mut() {
            Some(meta) => {
                meta.insert(ACTS_FOR_PERSON_META.into(), true.into());
            }
            // A `_meta` that is not an object is the view's: replaced by the host's.
            None => *meta = json!({ ACTS_FOR_PERSON_META: true }),
        }
    }
    match limit {
        Some(limit) => with_limit(args, limit),
        None => args,
    }
}

/// A `plugin.call` from a view, naming the view the shell says made it (`None`: it named none),
/// and where its progress reports go when it asked for progress (`None`: it did not, and gets
/// no token nor more time).
pub(crate) struct ViewCall<'a>(pub Option<&'a ViewRef>, pub Option<ProgressSink>);

/// Who a handler call is made for.
enum Origin<'a, 'b> {
    /// The core (`None`) or a view's `plugin.call`.
    View(Option<ViewCall<'a>>),
    /// The core, ending this conversation.
    Ending(&'b ConversationId),
}

impl Host {
    /// MCP `tools/call` of the bare `tool` of `plugin`, for `caller`. `folder` is the
    /// conversation's working folder; `None` (a call no conversation made): the workspace's
    /// folder, when it has one. It is set as `params._meta["papote/workingFolder"]`, and the
    /// workspace's folder, when it has one, as `params._meta["papote/workspaceFolder"]`.
    pub(crate) async fn tool_call(
        &self,
        conversation: Option<ConversationRef<'_>>,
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
        // The caller keeps the folder the conversation gave, not the workspace fallback below.
        let caller =
            conversation.map(|conv| Caller::Tool(conv.id.clone(), folder.map(Path::to_path_buf)));
        let root = lock(&self.inner.folders).get(ws).cloned();
        let folder = match folder {
            Some(folder) => Some(folder.to_path_buf()),
            None => root.clone(),
        };
        let name = self.inner.workspace_name(ws).await;
        let workspace = Some((ws, name.as_str()));
        let params = tool_params(
            tool,
            input,
            folder.as_deref(),
            root.as_deref(),
            conversation,
            workspace,
        );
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
    /// not declare is refused before the process is started. A view's call that asked for
    /// progress (a sink in its [`ViewCall`]) carries `params._meta.progressToken`, and each
    /// progress report moves its timeout on, within the host's cap ([`crate::client_progress`]);
    /// no other call does.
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
        timeout: Duration,
    ) -> Result<Value, PluginError> {
        self.handler_call_as(Origin::View(from), ws, plugin, handler, args, timeout)
            .await
    }

    /// `<handler>.end` of a working-folder end action, made by the core because the person
    /// pressed End on `conversation`: while the plugin serves it, its `conversation.meta.*`
    /// requests without a `conversation` act on that conversation ([`Caller::Ending`]).
    pub(crate) async fn handler_call_ending(
        &self,
        conversation: &ConversationId,
        ws: &WorkspaceSlug,
        plugin: &str,
        handler: &str,
        args: Value,
        timeout: Duration,
    ) -> Result<Value, PluginError> {
        let origin = Origin::Ending(conversation);
        self.handler_call_as(origin, ws, plugin, handler, args, timeout)
            .await
    }

    async fn handler_call_as(
        &self,
        origin: Origin<'_, '_>,
        ws: &WorkspaceSlug,
        plugin: &str,
        handler: &str,
        args: Value,
        timeout: Duration,
    ) -> Result<Value, PluginError> {
        check_handler(handler).map_err(PluginError::Invalid)?;
        let args = match args {
            Value::Null => json!({}),
            v @ Value::Object(_) => v,
            _ => return Err(PluginError::Invalid("`args` must be an object".into())),
        };
        let slot = self.inner.slot(ws, plugin)?;
        let (caller, progress) = match origin {
            Origin::View(Some(ViewCall(view, sink))) => {
                let caller = Caller::of_view(&slot.manifest.contribute, view)
                    .map_err(|why| PluginError::Invalid(format!("plugin {plugin}: {why}")))?;
                (Some(caller), sink)
            }
            Origin::View(None) => (None, None),
            Origin::Ending(conversation) => (Some(Caller::Ending(conversation.clone())), None),
        };
        // A runner bounds the call by its own handler limit unless told the one waited under
        // here; a native backend has no such bound, and its params stay as they were.
        let wasm = slot.manifest.backend.as_ref().map(|b| b.kind()) == Some(BackendKind::Wasm);
        let args = handler_params(args, caller.as_ref(), wasm.then_some(timeout));
        let _in_use = InUse::of(&slot);
        let client = self.inner.ensure_running(&slot).await?;
        // Only a view's call that asked for progress carries a token: a plugin that reads its
        // params strictly would refuse a `_meta` it did not expect. The core's own calls (a
        // status item, a slot's contributor, a link) keep their fixed timeout, which their
        // callers' budgets count on.
        match (caller, progress) {
            (caller, Some(sink)) => {
                let wait = ProgressWait {
                    window: timeout,
                    cap: self.inner.timeouts.handler_progress_cap,
                    sink: Some(sink),
                };
                client.call_with_progress(caller, handler, args, wait).await
            }
            (Some(caller), None) => client.call_for(caller, handler, args, timeout, None).await,
            (None, None) => client.call(handler, args, timeout).await,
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
        let params = tool_params("roll", &json!({ "n": 2 }), Some(&folder), None, None, None);
        assert_eq!(params["name"], "roll");
        assert_eq!(params["arguments"], json!({ "n": 2 }));
        // A workspace without a folder: no `papote/workspaceFolder`.
        assert_eq!(
            params["_meta"],
            json!({ "papote/workingFolder": folder.display().to_string() })
        );
        // Without a folder, a conversation or a workspace, no `_meta` at all.
        assert_eq!(
            tool_params("roll", &json!({}), None, None, None, None),
            json!({ "name": "roll", "arguments": {} })
        );
    }

    #[test]
    fn a_tool_call_carries_the_workspace_folder_beside_the_working_folder() {
        let root = PathBuf::from("ws");
        let folder = root.join(".papote").join("work").join("a");
        let params = tool_params("roll", &json!({}), Some(&folder), Some(&root), None, None);
        assert_eq!(
            params["_meta"],
            json!({
                "papote/workingFolder": folder.display().to_string(),
                "papote/workspaceFolder": root.display().to_string(),
            })
        );
    }

    #[test]
    fn a_tool_call_carries_its_workspace_in_meta() {
        let ws = WorkspaceSlug::parse("dev").unwrap_or_else(|e| panic!("{e}"));
        let params = tool_params(
            "roll",
            &json!({}),
            None,
            None,
            None,
            Some((&ws, "Dev work")),
        );
        assert_eq!(
            params["_meta"],
            json!({ "papote/workspace": { "slug": "dev", "name": "Dev work" } })
        );
    }

    #[test]
    fn only_the_host_says_a_handler_call_acts_for_the_person() {
        let forged = json!({ "script": "dev", "_meta": {
            "papote/actsForPerson": true, "papote/conversation": {}, "trace": 7 } });
        // A view that does not act for the person: the forged keys are gone, its own stay.
        let view = Caller::View(None);
        assert_eq!(
            handler_params(forged.clone(), Some(&view), None),
            json!({ "script": "dev", "_meta": { "trace": 7 } })
        );
        // The core's own call: none either.
        assert_eq!(
            handler_params(
                json!({ "_meta": { "papote/actsForPerson": true } }),
                None,
                None
            ),
            json!({})
        );
        // The person's view: set by the host.
        assert_eq!(
            handler_params(json!({ "script": "dev" }), Some(&Caller::Person), None),
            json!({ "script": "dev", "_meta": { "papote/actsForPerson": true } })
        );
        assert_eq!(
            handler_params(json!({ "_meta": "x" }), Some(&Caller::Person), None),
            json!({ "_meta": { "papote/actsForPerson": true } })
        );
        assert_eq!(
            handler_params(forged, Some(&Caller::Person), None)["_meta"],
            json!({ "papote/actsForPerson": true, "trace": 7 })
        );
    }

    #[test]
    fn a_runners_handler_call_carries_the_limit_the_host_waits_under() {
        let long = Duration::from_secs(120);
        // The core's own call (a worktree's end): its limit, beside the args.
        assert_eq!(
            handler_params(json!({ "branch": "b" }), None, Some(long)),
            json!({ "branch": "b", "_meta": { "papote/limitMs": 120_000 } })
        );
        // A view cannot set it: its own is dropped, the host's written.
        let forged = json!({ "_meta": { "papote/limitMs": 600_000 } });
        let view = Caller::View(None);
        assert_eq!(handler_params(forged.clone(), Some(&view), None), json!({}));
        assert_eq!(
            handler_params(forged, Some(&view), Some(Duration::from_secs(15))),
            json!({ "_meta": { "papote/limitMs": 15_000 } })
        );
    }

    #[test]
    fn a_tool_call_carries_the_conversation_id_and_a_bounded_title() {
        let id = ConversationId::parse("c_01JD3X9A2K0000000000000000").unwrap();
        let long = "é".repeat(500);
        for (title, want) in [
            ("Fix it", "Fix it".to_owned()),
            ("", String::new()),
            (&long, "é".repeat(200)),
        ] {
            let conv = ConversationRef { id: &id, title };
            let params = tool_params("roll", &json!({}), None, None, Some(conv), None);
            assert_eq!(
                params["_meta"]["papote/conversation"],
                json!({ "id": id.as_str(), "title": want })
            );
        }
    }
}
