//! The `mcp.*` methods: Settings › MCP servers (wiki: External MCP servers › The settings page,
//! Methods), through the core's [`papote_core::link::LinkAdmin`]. Every change is published
//! on the topic `mcpLinks` ([`McpLinksSnapshot`], `set ["links"]` whole), whoever made it.
//!
//! | Method | Params | Result |
//! |---|---|---|
//! | `mcp.list` | `{}` | [`McpLinksSnapshot`] |
//! | `mcp.test` | [`McpTestParams`] | [`DraftTest`] |
//! | `mcp.add` | [`McpAddParams`] | [`McpLinkResult`] |
//! | `mcp.update` | [`McpUpdateParams`] | [`McpLinkResult`] |
//! | `mcp.check` | [`McpLinkParams`] | [`McpLinkResult`] |
//! | `mcp.remove` | [`McpLinkParams`] | `{}` |
//! | `mcp.enable` | [`McpEnableParams`] | [`McpLinkResult`] |
//! | `mcp.setTool` | [`McpSetToolParams`] | [`McpLinkResult`] |
//! | `mcp.signIn` | [`McpLinkParams`] | [`McpSignInResult`] |
//! | `mcp.cancelSignIn` | [`McpLinkParams`] | `{}` |
//!
//! Errors: a refused draft, id, tool or secret `-32602`, with [`InvalidFieldData`] when the
//! field is known (and for `mcp.signIn` of a link that is not OAuth); an unknown link or
//! workspace `-32001`
//! ([`NotFoundData`]); `-32002` with [`McpRefusalData`] when the server could not be read, an
//! address needs the person's confirmation, or a plugin of the id is added, and with
//! [`crate::secret_methods::SecretsRefusalData`] `locked` while the secret store is locked.
//! `mcp.signIn` answers `-32002` `failed` when the sign-in cannot begin (its words say why:
//! discovery failed, the server needs a client id, it asks for no sign-in).
//!
//! **Sign in** answers the address to open at once; how the sign-in ends (signed in, or why
//! not) is the link's status on the topic, saved when the browser comes back, the listener
//! times out (5 minutes) or the person cancels (`mcp.cancelSignIn`).
//!
//! **Behind `mcpServers`** (Settings › Experimental, off by default): while it is off every
//! method answers `-32008` with
//! [`FeatureDisabledData`](crate::error_data::FeatureDisabledData) before its params are
//! checked, so no server is connected to and no link is made or changed, but `mcp.list` and the
//! two that only take a saved link's access away: `mcp.remove`, and `mcp.enable` with
//! `"on": false` (so the person can revoke a link without turning the feature on; a link's
//! session was ended when it was turned off, so they reach no server). `mcp.list` and the topic
//! `mcpLinks` still answer the saved links as they stand (records only, nothing is read from
//! a server), and the shell hides the page on the flag (`experimental.get`,
//! `experimental.changed`).
//!
//! [`McpLinksSnapshot`]: papote_core::link::view::McpLinksSnapshot

use crate::error_data::{InvalidFieldData, NotFoundData, data};
use crate::experimental_methods::feature_disabled;
use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::experimental::ExperimentalFlag;
use papote_core::ids::WorkspaceSlug;
use papote_core::link::local::LocalAddress;
use papote_core::link::view::McpLinkView;
use papote_core::link::{DraftTest, LinkDraft, LinkError, LinkId, ToolChange};
use papote_core::link_mcp::MCP_SERVERS_OFF;
use papote_core::not_found::NotFoundReason;
use papote_core::permission_items::Size;
use papote_core::secret_store::SecretStoreError;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

/// `mcp.test` params: the draft to connect with, its secret used for this test only.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct McpTestParams {
    /// The fields and the secret the person typed.
    pub draft: LinkDraft,
}

/// `mcp.add` params.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct McpAddParams {
    /// The draft, as tested.
    pub draft: LinkDraft,
    /// The tools left on, by the name Papote offers them (`LinkTool.name` of the test). Every
    /// tool read is approved; only these are on.
    pub tools: Vec<String>,
    /// The workspace to turn it on in at once.
    #[serde(default)]
    #[ts(optional)]
    pub workspace: Option<WorkspaceSlug>,
}

/// `mcp.update` params: the link `draft.id` takes the draft's fields.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct McpUpdateParams {
    /// The link's fields; `secret` only to replace the saved one, required when the address's
    /// origin or the kind of authentication changes.
    pub draft: LinkDraft,
}

/// `mcp.check`, `mcp.remove`, `mcp.signIn` and `mcp.cancelSignIn` params.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct McpLinkParams {
    /// The link.
    pub link: LinkId,
}

/// `mcp.enable` params.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct McpEnableParams {
    /// The workspace the switch acts on.
    pub workspace: WorkspaceSlug,
    /// The link.
    pub link: LinkId,
    /// On or off.
    pub on: bool,
}

/// `mcp.setTool` params: each field left out keeps its value.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct McpSetToolParams {
    /// The link.
    pub link: LinkId,
    /// The tool, by the name Papote offers it.
    pub tool: String,
    /// Its switch.
    #[serde(default)]
    #[ts(optional)]
    pub on: Option<bool>,
    /// Its risk size.
    #[serde(default)]
    #[ts(optional)]
    pub size: Option<Size>,
    /// Approve (or withdraw the approval of) its description and schema as they are.
    #[serde(default)]
    #[ts(optional)]
    pub approve: Option<bool>,
}

/// The result of a method that changed one link: the link as it is now.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct McpLinkResult {
    /// The link.
    pub link: McpLinkView,
}

/// The result of `mcp.signIn`: the address the shell opens in the system browser (https only).
/// The sign-in's end is the link's status on the topic `mcpLinks`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct McpSignInResult {
    /// The authorization server's address, with the request's parameters.
    pub address: String,
}

/// `data` of a `-32002` from an `mcp.*` method (besides a locked secret store).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "reason", rename_all = "kebab-case")]
#[ts(export)]
pub enum McpRefusalData {
    /// The server could not be reached or answered wrongly: the message says why.
    Failed,
    /// The server wants a token the draft has not got or refused the one given.
    NeedsSignIn,
    /// The address is on this computer or the person's network: confirm `local` and retry.
    NeedsConfirmation {
        /// The address to confirm.
        local: LocalAddress,
    },
    /// A plugin of the link's id is added in the workspace.
    PluginClash,
}

impl From<LinkError> for RpcError {
    fn from(e: LinkError) -> Self {
        let message = e.to_string();
        let refused = |reason: McpRefusalData| RpcError {
            code: codes::CONFLICT,
            message: message.clone(),
            data: data(&reason),
        };
        match e {
            LinkError::Invalid(_) => RpcError::new(codes::INVALID_PARAMS, message),
            LinkError::InvalidField { field, .. } => RpcError {
                code: codes::INVALID_PARAMS,
                message,
                data: data(&InvalidFieldData { field }),
            },
            LinkError::NotFound(_) => not_found(NotFoundReason::UnknownMcpLink, message),
            LinkError::SecretStoreLocked => SecretStoreError::Locked.into(),
            LinkError::Failed(_) => refused(McpRefusalData::Failed),
            LinkError::NeedsSignIn(_) => refused(McpRefusalData::NeedsSignIn),
            // The registry closed under it: the feature was turned off while it ran.
            LinkError::Refused(why) if why == MCP_SERVERS_OFF => {
                feature_disabled(ExperimentalFlag::McpServers)
            }
            LinkError::Refused(_) => refused(McpRefusalData::PluginClash),
            LinkError::LocalAddress { address, .. } => match LocalAddress::of(address) {
                Some(local) => refused(McpRefusalData::NeedsConfirmation { local }),
                None => refused(McpRefusalData::Failed),
            },
            // Saved, but not sure to survive a power cut: the store's own words, as
            // `secrets.*` answers them.
            LinkError::Store(_) | LinkError::NotDurable(_) => {
                RpcError::new(codes::INTERNAL, message)
            }
        }
    }
}

/// The methods refused (`-32008`) while the `mcpServers` experimental feature is off: every
/// one but `mcp.list` and the two that only take a saved link's access away, `mcp.remove` and
/// `mcp.enable` turning it off ([`gated`]).
const GATED: [&str; 7] = [
    "mcp.test",
    "mcp.add",
    "mcp.update",
    "mcp.check",
    "mcp.setTool",
    "mcp.signIn",
    "mcp.cancelSignIn",
];

/// Whether `method` with `params` is refused while MCP servers are off. `mcp.enable` is,
/// unless it says `"on": false`: turning a link off (or removing it) while off lets the person
/// take back a saved link's access without turning the feature on first; nothing of it
/// connects (the sessions were ended when the feature was turned off).
fn gated(method: &str, params: &Value) -> bool {
    match method {
        "mcp.enable" => params.get("on").and_then(Value::as_bool) != Some(false),
        _ => GATED.contains(&method),
    }
}

fn not_found(reason: NotFoundReason, message: String) -> RpcError {
    RpcError {
        code: codes::NOT_FOUND,
        message,
        data: data(&NotFoundData { reason }),
    }
}

impl App {
    /// `mcp.*` methods; `None` for another method.
    pub(crate) async fn call_mcp_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        let admin = &self.links.admin;
        if gated(method, &params) && !self.experimental.now().mcp_servers {
            return Some(Err(feature_disabled(ExperimentalFlag::McpServers)));
        }
        Some(match method {
            "mcp.list" => match admin.list().await {
                Ok(list) => to_json(list),
                Err(e) => Err(e.into()),
            },
            "mcp.test" => self.mcp_test(params).await,
            "mcp.add" => self.mcp_add(params).await,
            "mcp.update" => self.mcp_update(params).await,
            "mcp.check" => self.mcp_check(params).await,
            "mcp.remove" => self.mcp_remove(params).await,
            "mcp.enable" => self.mcp_enable(params).await,
            "mcp.setTool" => self.mcp_set_tool(params).await,
            "mcp.signIn" => self.mcp_sign_in(params).await,
            "mcp.cancelSignIn" => self.mcp_cancel_sign_in(params).await,
            _ => return None,
        })
    }

    async fn mcp_test(&self, params: Value) -> Result<Value, RpcError> {
        let p: McpTestParams = parse_params(params)?;
        let tested: DraftTest = self.links.admin.test(&p.draft).await?;
        to_json(tested)
    }

    async fn mcp_add(&self, params: Value) -> Result<Value, RpcError> {
        let p: McpAddParams = parse_params(params)?;
        if let Some(workspace) = &p.workspace {
            self.known_workspace(workspace).await?;
        }
        let added = self
            .links
            .admin
            .add(&p.draft, &p.tools, p.workspace.as_ref());
        link_result(added.await?)
    }

    async fn mcp_update(&self, params: Value) -> Result<Value, RpcError> {
        let p: McpUpdateParams = parse_params(params)?;
        link_result(self.links.admin.update(&p.draft).await?)
    }

    async fn mcp_check(&self, params: Value) -> Result<Value, RpcError> {
        let p: McpLinkParams = parse_params(params)?;
        link_result(self.links.admin.check(&p.link).await?)
    }

    async fn mcp_remove(&self, params: Value) -> Result<Value, RpcError> {
        let p: McpLinkParams = parse_params(params)?;
        self.links.admin.remove(&p.link).await?;
        Ok(json!({}))
    }

    async fn mcp_enable(&self, params: Value) -> Result<Value, RpcError> {
        let p: McpEnableParams = parse_params(params)?;
        self.known_workspace(&p.workspace).await?;
        let view = self.links.admin.enable(&p.workspace, &p.link, p.on);
        link_result(view.await?)
    }

    async fn mcp_set_tool(&self, params: Value) -> Result<Value, RpcError> {
        let p: McpSetToolParams = parse_params(params)?;
        let change = ToolChange {
            on: p.on,
            size: p.size,
            approve: p.approve,
        };
        let view = self.links.admin.set_tool(&p.link, &p.tool, change);
        link_result(view.await?)
    }

    async fn mcp_sign_in(&self, params: Value) -> Result<Value, RpcError> {
        let p: McpLinkParams = parse_params(params)?;
        let address = self.links.admin.sign_in(&p.link).await?;
        to_json(McpSignInResult { address })
    }

    async fn mcp_cancel_sign_in(&self, params: Value) -> Result<Value, RpcError> {
        let p: McpLinkParams = parse_params(params)?;
        self.links.admin.cancel_sign_in(&p.link).await?;
        Ok(json!({}))
    }

    /// `-32001` `unknown-workspace` unless `workspace` exists.
    async fn known_workspace(&self, workspace: &WorkspaceSlug) -> Result<(), RpcError> {
        let found = self.links.records.workspace(workspace).await;
        match found.map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))? {
            Some(_) => Ok(()),
            None => Err(not_found(
                NotFoundReason::UnknownWorkspace,
                format!("no workspace {workspace}"),
            )),
        }
    }
}

fn link_result(link: McpLinkView) -> Result<Value, RpcError> {
    to_json(McpLinkResult { link })
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::link::LinkField;

    #[test]
    fn a_refused_field_is_named_in_the_error_data() {
        let named: RpcError = LinkError::field(LinkField::HeaderName, "bad").into();
        assert_eq!(named.code, codes::INVALID_PARAMS);
        assert_eq!(named.data, Some(json!({ "field": "headerName" })));
        let unnamed: RpcError = LinkError::Invalid("bad".into()).into();
        assert_eq!((unnamed.code, unnamed.data), (codes::INVALID_PARAMS, None));
        let card: RpcError = papote_core::engine::EngineError::InvalidField {
            field: LinkField::Tools,
            message: "bad".into(),
        }
        .into();
        assert_eq!(card.data, Some(json!({ "field": "tools" })));
    }

    #[test]
    fn a_sign_in_that_cannot_begin_is_refused_in_its_words() {
        let words = papote_mcp_client::oauth::NEEDS_CLIENT_ID;
        let failed: RpcError = LinkError::Failed(words.into()).into();
        assert_eq!(failed.code, codes::CONFLICT);
        assert_eq!(failed.message, words);
        assert_eq!(failed.data, Some(json!({ "reason": "failed" })));
        let locked: RpcError = LinkError::SecretStoreLocked.into();
        assert_eq!(locked.data, Some(json!({ "reason": "locked" })));
    }

    #[test]
    fn a_change_saved_but_unsure_answers_the_stores_words() {
        let words = "the change was saved, but it may not survive a power cut";
        let unsure: RpcError = LinkError::NotDurable(words.into()).into();
        assert_eq!(
            (unsure.code, unsure.message.as_str()),
            (codes::INTERNAL, words)
        );
        assert_eq!(unsure.data, None, "no refusal: nothing was refused");
    }
}
