//! `plugin.reload`, `plugin.grantNew`, `plugin.ungranted` and `plugin.dismissNew`: **Reload** of
//! a plugin rebuilt in its folder (wiki: Plugin runtime › As built: Reload;
//! [`papote_core::plugin::reload`]), and what a manifest read at start asks for beyond a grant.
//!
//! `plugin.reload` `{ plugin }` is instance-wide: it reads the plugin's `plugin.json` again,
//! puts it in force in every workspace it is added to (a running process restarted from a new
//! dev copy), then sends every connection `plugin.reloaded` `{ plugin }`, on which the shell
//! reloads the plugin's open views. Its answer lists, per workspace, what the manifest asks for
//! beyond the grant there; `plugin.grantNew` `{ workspace, plugin, permissions }` grants
//! exactly that once the person confirms it, refused `-32002` `changed` otherwise.
//!
//! A manifest changed on disk while Papote was closed is read at start with no Reload:
//! `plugin.ungranted` `{ workspace? }`, which a window calls when it connects, lists what each
//! added plugin's manifest asks for beyond its grant, computed from the current state, as
//! `plugin.reload` answers it. The person confirms with `plugin.grantNew` or closes the card
//! with `plugin.dismissNew` `{ workspace, plugin, permissions }`, which records it so it is not
//! asked again ([`papote_core::plugin::new_asks`]). Neither grants anything by itself.

use crate::methods::App;
use crate::plugin_life_rpc::{
    PluginDismissNewParams, PluginGrantNewParams, PluginReloadParams, PluginUngrantedParams,
    PluginUngrantedResult,
};
use crate::rpc::{RpcError, parse_params, to_json};
use papote_core::plugin::reload::{PluginReload, PluginReloaded};
use papote_core::plugin::request_view::sized_all;
use serde_json::{Value, json};

impl App {
    pub(crate) async fn plugin_reload(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginReloadParams = parse_params(params)?;
        let mut reload = self.plugins.reload(&p.plugin).await?;
        self.size_requests(std::slice::from_mut(&mut reload)).await;
        self.hub.plugin_reloaded(&PluginReloaded {
            plugin: reload.plugin.clone(),
        });
        to_json(&reload)
    }

    pub(crate) async fn plugin_grant_new(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginGrantNewParams = parse_params(params)?;
        self.plugins
            .grant_new(&p.workspace, &p.plugin, &p.permissions, &p.declined)
            .await?;
        Ok(json!({}))
    }

    pub(crate) async fn plugin_ungranted(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginUngrantedParams = parse_params(params)?;
        let mut plugins = self.plugins.new_asks(p.workspace.as_ref()).await?;
        self.size_requests(&mut plugins).await;
        to_json(&PluginUngrantedResult { plugins })
    }

    pub(crate) async fn plugin_dismiss_new(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginDismissNewParams = parse_params(params)?;
        self.plugins
            .dismiss_new(&p.workspace, &p.plugin, &p.permissions)
            .await?;
        Ok(json!({}))
    }

    /// Sizes each new item by the person's Risk sizes table, not only Papote's rows.
    async fn size_requests(&self, answers: &mut [PluginReload]) {
        let sizes = self.engine.risk_sizes().await;
        for new in answers.iter_mut().flat_map(|a| a.ungranted.iter_mut()) {
            new.requests = sized_all(std::mem::take(&mut new.requests), &sizes);
        }
    }
}
