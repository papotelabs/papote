//! The `plugin.*` methods and the `workspace/<slug>/plugins` topic's snapshot, each a call
//! through the core's plugin gateway (which checks the workspace exists). `plugin.details` and
//! `plugin.asset` are instance-wide, like Settings › Marketplace, and take no workspace.
//! `plugin.add`, `plugin.addPlan`, `plugin.remove` and `plugin.list` change or read the
//! plugins added to a workspace. `plugin.add` takes the plan the person confirmed and is
//! refused (`changed`) when adding would now add or grant anything else. A rule's refusal is
//! `-32002` with `ChangeRefusalData` (`reason`: `already-added`, `requirement`,
//! `conflict`, `changed`, `required-by`), `plugin.addPlan` included; a change of the same
//! workspace under way is `-32003`, from `plugin.add`, `plugin.remove` and `plugin.revoke`
//! (`plugin.addPlan` takes no lock). `plugin.revoke` takes entries out of an added plugin's
//! grant ([`papote_core::plugin::revoke`]), refused `changed` when one is no longer there.
//! Every `-32001` carries `NotFoundData`, every `-32005` `PluginUnavailableData` and every
//! `-32006` `PluginErrorData` ([`crate::error_data`]).
//!
//! `plugin.runCommand`, `plugin.runMenuItem` and `plugin.search` name a `shell.command`, a
//! `shell.menu` item or a `shell.search` provider rather than a handler: the core builds the
//! slot's params, and answers a command's or item's `route` as a checked address
//! ([`papote_core::plugin::slot_route`]).
//!
//! `link.resolve` resolves a batch of links through the owners of their schemes (`shell.link`,
//! [`papote_core::plugin::links`]); a link that does not resolve is a result with `error`, not
//! an error of the call.
//!
//! Images reach the shell as base64 in `plugin.asset`, not over an HTTP route: the server has
//! only the WebSocket, whose token an `<img src>` could not carry.

use crate::error_data::{
    NotFoundData, PluginErrorData, PluginUnavailableData, UnavailableReason, bounded_plugin_data,
    data,
};
use crate::hub::{ConnId, Outbox};
use crate::methods::App;
use crate::plugin_life_rpc::{
    PluginChangePermissionsParams, PluginChangePermissionsResult, PluginDetectProgramsParams,
    PluginDetectProgramsResult, PluginPermissionsParams, PluginRevokeParams, PluginRevokeResult,
    PluginViewOpenParams,
};
use crate::plugin_rpc::{
    LinkResolveParams, LinkResolveResult, PluginAddParams, PluginAddPlanParams,
    PluginAddPlanResult, PluginAddResult, PluginAssetParams, PluginAssetResult, PluginCallParams,
    PluginCallResult, PluginDetailsParams, PluginDetailsResult, PluginListParams,
    PluginRefreshStatusParams, PluginRefreshStatusResult, PluginRemoveParams, PluginRestartParams,
    PluginRunCommandParams, PluginRunMenuItemParams, PluginRunResult, PluginSearchParams,
    PluginViewParams, PluginViewResult,
};
use crate::rpc::{Request, RpcError, codes, parse_params, to_json};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use papote_core::ids::WorkspaceSlug;
use papote_core::link::id::check_add_plugin;
use papote_core::link::{LinkId, LinkStore};
use papote_core::plugin::PluginError;
use papote_core::plugin::gateway::GatewayError;
use papote_core::plugin::gateway::SearchQuery;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::permissions_view;
use papote_core::plugin::refusal::{ChangeRefusalData, PluginRef};
use papote_core::plugin::request_view::sized_all;
use papote_core::plugin::view::PluginsSnapshot;
use serde_json::{Value, json};

impl From<PluginError> for RpcError {
    fn from(e: PluginError) -> Self {
        let unavailable = |reason| {
            (
                codes::PLUGIN_UNAVAILABLE,
                data(&PluginUnavailableData { reason }),
            )
        };
        let (code, data) = match &e {
            PluginError::NotFound { reason, .. } => {
                (codes::NOT_FOUND, data(&NotFoundData { reason: *reason }))
            }
            PluginError::Invalid(_) => (codes::INVALID_PARAMS, None),
            PluginError::Unavailable(_) => unavailable(UnavailableReason::Unavailable),
            PluginError::Timeout(_) => unavailable(UnavailableReason::Timeout),
            PluginError::Protocol(_) => unavailable(UnavailableReason::Protocol),
            PluginError::Remote {
                code,
                message,
                data: remote,
            } => (
                codes::PLUGIN_ERROR,
                data(&PluginErrorData {
                    code: *code,
                    message: message.clone(),
                    data: bounded_plugin_data(remote.as_ref()),
                }),
            ),
        };
        RpcError {
            code,
            message: e.to_string(),
            data,
        }
    }
}

impl From<GatewayError> for RpcError {
    fn from(e: GatewayError) -> Self {
        match e {
            GatewayError::Plugin(e) => e.into(),
            GatewayError::Refused(e) => RpcError {
                code: codes::CONFLICT,
                message: e.to_string(),
                data: data(&e.data()),
            },
            GatewayError::Busy => RpcError::new(codes::BUSY, e.to_string()),
            GatewayError::Store(e) => RpcError::new(codes::INTERNAL, e.to_string()),
        }
    }
}

impl App {
    /// The topic's snapshot; starts the plugins whose status items need a value.
    pub(crate) async fn plugins_snapshot(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<PluginsSnapshot, RpcError> {
        Ok(self.plugins.snapshot(slug).await?)
    }

    /// `plugin.*` methods; `None` for another method.
    pub(crate) async fn call_plugin_method(
        &self,
        method: &str,
        conn: ConnId,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        let result = match method {
            "plugin.runCommand" => self.plugin_run_command(params).await,
            "plugin.runMenuItem" => self.plugin_run_menu_item(params).await,
            "plugin.search" => self.plugin_search(params).await,
            "plugin.refreshStatus" => self.plugin_refresh_status(params).await,
            "plugin.view" => self.plugin_view(params).await,
            "plugin.restart" => self.plugin_restart(params).await,
            "plugin.reload" => self.plugin_reload(params).await,
            "plugin.grantNew" => self.plugin_grant_new(params).await,
            "plugin.details" => self.plugin_details(params).await,
            "plugin.asset" => self.plugin_asset(params).await,
            "plugin.add" => self.plugin_add(params).await,
            "plugin.addPlan" => self.plugin_add_plan(params).await,
            "plugin.remove" => self.plugin_remove(params).await,
            "plugin.revoke" => self.plugin_revoke(params).await,
            "plugin.permissions" => self.plugin_permissions(params).await,
            "plugin.changePermissions" => self.plugin_change_permissions(params).await,
            "plugin.list" => self.plugin_list(params).await,
            "plugin.installed" => self.plugin_installed(params).await,
            "plugin.installPlan" => self.plugin_install_plan(params).await,
            "plugin.install" => self.plugin_install(params).await,
            "plugin.undoInstall" => self.plugin_undo_install(params).await,
            "plugin.uninstall" => self.plugin_uninstall(params).await,
            m if crate::remote_methods::METHODS.contains(&m) => {
                self.call_remote_method(m, params).await
            }
            m if crate::source_install_methods::METHODS.contains(&m) => {
                self.call_source_install_method(m, params).await
            }
            m if crate::local_sources::METHODS.contains(&m) => {
                self.call_local_sources_method(m, params).await
            }
            m if crate::source_add_methods::METHODS.contains(&m) => {
                self.call_source_add_method(m, params).await
            }
            m if crate::updates_methods::METHODS.contains(&m) => {
                self.call_updates_method(m, params).await
            }
            m if crate::sources_methods::METHODS.contains(&m) => {
                self.call_sources_method(m, params).await
            }
            "plugin.detectPrograms" => self.plugin_detect_programs(params).await,
            "plugin.viewOpened" => self.plugin_view_opened(conn, params).await,
            "plugin.viewClosed" => self.plugin_view_closed(conn, params).await,
            "plugin.reveal" => self.plugin_reveal(params).await,
            "link.resolve" => self.link_resolve(params).await,
            _ => return None,
        };
        self.automations_after_plugin_method(method, &result);
        Some(result)
    }

    async fn plugin_add(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginAddParams = parse_params(params)?;
        refuse_link_clash(
            self.links.admin.ports().store.as_ref(),
            &p.workspace,
            &p.plugin,
        )
        .await?;
        let added = self.plugins.add(&p.workspace, &p.plugin, &p.plan).await?;
        to_json(&PluginAddResult { added })
    }

    async fn plugin_add_plan(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginAddPlanParams = parse_params(params)?;
        refuse_link_clash(
            self.links.admin.ports().store.as_ref(),
            &p.workspace,
            &p.plugin,
        )
        .await?;
        let plan = self.plugins.add_plan(&p.workspace, &p.plugin).await?;
        // Sized by the person's Risk sizes table, not only Papote's rows.
        let plan = plan.with_sizes(&self.engine.risk_sizes().await);
        to_json(&PluginAddPlanResult { plan })
    }

    async fn plugin_remove(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginRemoveParams = parse_params(params)?;
        self.plugins.remove(&p.workspace, &p.plugin).await?;
        self.automations_after_removal(&p.workspace, &p.plugin)
            .await;
        Ok(json!({}))
    }

    /// "What it may touch" on the plugin settings page: entries taken out of the grant.
    async fn plugin_revoke(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginRevokeParams = parse_params(params)?;
        let restarted = self
            .plugins
            .revoke(&p.workspace, &p.plugin, &p.permissions)
            .await?;
        to_json(&PluginRevokeResult { restarted })
    }

    /// "What it may touch": the plugin's Granted and Blocked items, each with its size.
    async fn plugin_permissions(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginPermissionsParams = parse_params(params)?;
        let grant = self.plugins.grant_of(&p.workspace, &p.plugin).await?;
        let sizes = self.engine.risk_sizes().await;
        to_json(permissions_view::of_grant(&grant, &sizes))
    }

    /// **Remove**, **Block** and **Unblock** on a plugin's page.
    async fn plugin_change_permissions(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginChangePermissionsParams = parse_params(params)?;
        let (grant, restarted) = self
            .plugins
            .change_items(&p.workspace, &p.plugin, &p.change)
            .await?;
        let sizes = self.engine.risk_sizes().await;
        to_json(&PluginChangePermissionsResult {
            permissions: permissions_view::of_grant(&grant, &sizes),
            restarted,
        })
    }

    /// **Detect again**: the plugin's programs found and checked anew, its grant updated.
    async fn plugin_detect_programs(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginDetectProgramsParams = parse_params(params)?;
        let grant = self
            .plugins
            .detect_programs(&p.workspace, &p.plugin)
            .await?;
        to_json(&PluginDetectProgramsResult {
            programs: grant.program_checks,
        })
    }

    /// A view of the plugin opened in this connection's shell: the plugin is not idle while
    /// it is open. Released by `plugin.viewClosed` or when the connection ends.
    async fn plugin_view_opened(&self, conn: ConnId, params: Value) -> Result<Value, RpcError> {
        let p: PluginViewOpenParams = parse_params(params)?;
        self.plugins
            .view_opened(conn, &p.workspace, &p.plugin)
            .await?;
        Ok(json!({}))
    }

    /// A view closed: the terminal streams of this connection that it alone let attach end.
    async fn plugin_view_closed(&self, conn: ConnId, params: Value) -> Result<Value, RpcError> {
        let p: PluginViewOpenParams = parse_params(params)?;
        self.plugins.view_closed(conn, &p.workspace, &p.plugin);
        self.pty_view_closed(conn, &p.workspace, &p.plugin).await;
        Ok(json!({}))
    }

    async fn plugin_list(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginListParams = parse_params(params)?;
        to_json(&self.plugins.list(&p.workspace).await?)
    }

    async fn link_resolve(&self, params: Value) -> Result<Value, RpcError> {
        let p: LinkResolveParams = parse_params(params)?;
        let results = self
            .plugins
            .resolve_links_of(&p.workspace, p.links, p.conversation.as_ref())
            .await?;
        to_json(&LinkResolveResult { results })
    }

    async fn plugin_details(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginDetailsParams = parse_params(params)?;
        let mut details = self
            .plugins
            .details(&p.plugin, p.workspace.as_ref())
            .await?;
        // Sized by the person's Risk sizes table, not only Papote's rows.
        let sizes = self.engine.risk_sizes().await;
        details.requests = sized_all(std::mem::take(&mut details.requests), &sizes);
        to_json(&PluginDetailsResult { details })
    }

    async fn plugin_asset(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginAssetParams = parse_params(params)?;
        let asset = self.plugins.asset(&p.plugin, &p.path).await?;
        to_json(&PluginAssetResult {
            path: p.path,
            mime: asset.mime.to_owned(),
            data: STANDARD.encode(&asset.bytes),
        })
    }

    /// `plugin.call`, from [`App::call`]: asked with `progress`, its handler's progress reaches
    /// this connection as `plugin.callProgress` naming the request
    /// ([`crate::plugin_call_progress`]).
    pub(crate) async fn plugin_call(
        &self,
        outbox: &Outbox,
        req: &Request,
    ) -> Result<Value, RpcError> {
        let p: PluginCallParams = parse_params(req.params.clone())?;
        let args = p.args.unwrap_or_else(|| json!({}));
        let (ws, plugin, view, handler) = (&p.workspace, &p.plugin, p.view.as_ref(), &p.handler);
        let value = if p.progress == Some(true) {
            let sink = crate::plugin_call_progress::sink(outbox.clone(), req.id.clone());
            let call = self
                .plugins
                .call_with_progress(ws, plugin, view, handler, args, sink);
            call.await?
        } else {
            self.plugins.call(ws, plugin, view, handler, args).await?
        };
        to_json(&PluginCallResult { value })
    }

    async fn plugin_run_command(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginRunCommandParams = parse_params(params)?;
        let answer = self
            .plugins
            .run_command(
                &p.workspace,
                &p.plugin,
                &p.command,
                p.context.unwrap_or_default(),
            )
            .await?;
        to_json(&PluginRunResult {
            value: answer.value,
            route: answer.route,
        })
    }

    async fn plugin_run_menu_item(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginRunMenuItemParams = parse_params(params)?;
        let answer = self
            .plugins
            .run_menu_item(
                &p.workspace,
                &p.plugin,
                &p.item,
                &p.place,
                p.context.unwrap_or_default(),
            )
            .await?;
        to_json(&PluginRunResult {
            value: answer.value,
            route: answer.route,
        })
    }

    async fn plugin_search(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginSearchParams = parse_params(params)?;
        let query = SearchQuery {
            query: p.query,
            seq: u64::from(p.seq),
            limit: p.limit,
            context: p.context.unwrap_or_default(),
            locale: p.locale,
        };
        let value = self
            .plugins
            .search(&p.workspace, &p.plugin, &p.provider, query)
            .await?;
        to_json(&PluginCallResult { value })
    }

    async fn plugin_refresh_status(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginRefreshStatusParams = parse_params(params)?;
        let value = self
            .plugins
            .refresh_status(&p.workspace, &p.plugin, &p.id)
            .await?;
        to_json(&PluginRefreshStatusResult { value })
    }

    async fn plugin_view(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginViewParams = parse_params(params)?;
        let source = self
            .plugins
            .view_source(&p.workspace, &p.plugin, &p.path)
            .await?;
        to_json(&PluginViewResult {
            path: p.path,
            source,
        })
    }

    async fn plugin_restart(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginRestartParams = parse_params(params)?;
        self.plugins.restart(&p.workspace, &p.plugin).await?;
        Ok(json!({}))
    }
}

/// Refuses adding `plugin` to `workspace` while an MCP link of the same id is on there
/// (wiki: External MCP servers › Names): the two would share one dotted tool prefix. A `-32002`
/// of the `conflict` shape the shell already reads, with the link as `with`, and the words of
/// [`check_add_plugin`]. An id that is no plugin id is left to the gateway to refuse; a store
/// that fails is an internal error, not a pass.
async fn refuse_link_clash(
    store: &dyn LinkStore,
    workspace: &WorkspaceSlug,
    plugin: &str,
) -> Result<(), RpcError> {
    let Ok(id) = PluginId::parse(plugin) else {
        return Ok(());
    };
    let on = store
        .enabled(workspace)
        .await
        .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?;
    let Err(message) = check_add_plugin(&id, on.iter().map(|row| &row.link)) else {
        return Ok(());
    };
    let name = match LinkId::parse(plugin) {
        Ok(link) => store.link(&link).await.ok().flatten().map(|l| l.name),
        Err(_) => None,
    };
    let refusal = ChangeRefusalData::Conflict {
        plugin: PluginRef {
            id: plugin.to_owned(),
            name: None,
        },
        with: PluginRef {
            id: plugin.to_owned(),
            name,
        },
        plugins: vec![plugin.to_owned(), plugin.to_owned()],
    };
    Err(RpcError {
        code: codes::CONFLICT,
        message,
        data: data(&refusal),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::fakes::block_on;
    use papote_core::link::fake::FakeLinkStore;
    use papote_core::link::record::{Link, LinkAuth};

    fn store_with_lab_on(workspace: &WorkspaceSlug) -> FakeLinkStore {
        let lab = LinkId::parse("lab").unwrap();
        let link = Link::new(
            lab.clone(),
            "Lab server".into(),
            "https://lab.example/mcp".into(),
            LinkAuth::None,
        );
        let store = FakeLinkStore::with([link]);
        block_on(store.set_enabled(workspace, &lab, true)).unwrap();
        store
    }

    #[test]
    fn a_plugin_named_like_a_link_on_here_is_refused_as_a_conflict() {
        let ws = WorkspaceSlug::parse("dev").unwrap();
        let store = store_with_lab_on(&ws);
        let e = block_on(refuse_link_clash(&store, &ws, "lab")).unwrap_err();
        assert_eq!(e.code, codes::CONFLICT);
        assert!(e.message.contains("MCP link lab"), "{}", e.message);
        let data = e.data.unwrap();
        assert_eq!(data["reason"], "conflict");
        assert_eq!(data["with"], json!({ "id": "lab", "name": "Lab server" }));
        assert_eq!(data["plugin"]["id"], "lab");
    }

    #[test]
    fn another_id_or_another_workspace_is_not_refused() {
        let ws = WorkspaceSlug::parse("dev").unwrap();
        let other = WorkspaceSlug::parse("other").unwrap();
        let store = store_with_lab_on(&ws);
        assert!(block_on(refuse_link_clash(&store, &ws, "git")).is_ok());
        assert!(block_on(refuse_link_clash(&store, &other, "lab")).is_ok());
        assert!(block_on(refuse_link_clash(&store, &ws, "Not An Id")).is_ok());
    }
}
