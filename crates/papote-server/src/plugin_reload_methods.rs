//! `plugin.reload` and `plugin.grantNew`: **Reload** of a plugin rebuilt in its folder (wiki:
//! Plugin runtime › As built: Reload; [`papote_core::plugin::reload`]).
//!
//! `plugin.reload` `{ plugin }` is instance-wide: it reads the plugin's `plugin.json` again,
//! puts it in force in every workspace it is added to (a running process restarted from a new
//! dev copy), then sends every connection `plugin.reloaded` `{ plugin }`, on which the shell
//! reloads the plugin's open views. Its answer lists, per workspace, what the manifest asks for
//! beyond the grant there; `plugin.grantNew` `{ workspace, plugin, permissions }` grants
//! exactly that once the person confirms it, refused `-32002` `changed` otherwise.

use crate::methods::App;
use crate::plugin_life_rpc::{PluginGrantNewParams, PluginReloadParams};
use crate::rpc::{RpcError, parse_params, to_json};
use papote_core::plugin::reload::PluginReloaded;
use papote_core::plugin::request_view::sized_all;
use serde_json::{Value, json};

impl App {
    pub(crate) async fn plugin_reload(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginReloadParams = parse_params(params)?;
        let mut reload = self.plugins.reload(&p.plugin).await?;
        // Sized by the person's Risk sizes table, not only Papote's rows.
        let sizes = self.engine.risk_sizes().await;
        for new in &mut reload.ungranted {
            new.requests = sized_all(std::mem::take(&mut new.requests), &sizes);
        }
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
}
