//! `plugin.remoteList` and `plugin.remoteLogo`: the plugins the enabled sources offer, as the
//! Marketplace lists them beside the installed ones, and their logos (wiki: Updates and
//! distribution › Priority, shadowing and the card). Instance-wide: no workspace.
//!
//! **What is read:** each enabled source's last verified index (`plugin-sources/<id>/index.json`,
//! written by [`crate::source_checks`]) and `installed.json`; the merge is the core's
//! [`papote_core::plugin::remote::remote_list`], read by [`crate::remote_read::remote_plugins`].
//! A source is healthy when its row is `ok` and its index is for the channel it follows; any
//! other lists only the plugins installed from it (row 203 D8). Nothing is fetched to list: the
//! index is what the last check verified.
//!
//! **When to read again:** on `plugin.sourcesChanged` (a check ended, a source changed) and on
//! `plugin.installedChanged` (an install, an Undo, an uninstall): no notification of its own.
//!
//! **Logos** are fetched only when asked, from the address the source last answered from
//! ([`crate::catalogue_mirrors`]), checked against the length and SHA-256 of the index, and
//! kept in `plugin-sources/<id>/logos/`; a source that is not healthy serves only those
//! kept. `null` when the version names no logo (or the source no longer lists it); `-32001`
//! when it cannot be had now (unreachable, not the file signed, over the cap).
//!
//! **Behind `remoteMarketplace`:** it turns off only what fetches from the network (see
//! [`crate::source_gate`]). While it is off, `plugin.remoteList` lists only the plugins of the
//! offline-export sources (read from a folder; a saved local folder has no index, so it lists
//! nothing either way) and leaves out those of every network source. `plugin.remoteLogo` works
//! for an offline-export source (its logo is read from the folder) and answers `-32008`
//! (`FeatureDisabledData`) for any other, for it would fetch.

use crate::catalogue_mirrors::fetch_from_answered;
use crate::methods::App;
use crate::plugin_rpc::PluginAssetResult;
use crate::remote_read::{enabled, remote_plugins};
use crate::remote_rpc::{PluginRemoteListParams, PluginRemoteLogoParams};
use crate::rpc::{RpcError, codes, parse_params, to_json};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use papote_artifacts::client::logo::kept_logo;
use papote_artifacts::client::read_index;
use papote_core::plugin::remote::PluginRemoteListResult;
use papote_core::plugin::sources_edit::SourceRefusal;
use papote_core::plugin::store_page::ImageKind;
use papote_plugin_host::{MAX_IMAGE, MAX_SVG};
use serde_json::Value;

/// The methods of this module, for the `plugin.*` dispatch.
pub(crate) const METHODS: [&str; 2] = ["plugin.remoteList", "plugin.remoteLogo"];

impl App {
    /// The methods of [`METHODS`].
    pub(crate) async fn call_remote_method(
        &self,
        method: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        match method {
            "plugin.remoteList" => self.remote_list(params).await,
            "plugin.remoteLogo" => {
                self.require_source_gate(method, &params).await?;
                self.remote_logo(params).await
            }
            other => Err(RpcError::new(
                codes::METHOD_NOT_FOUND,
                format!("unknown method {other}"),
            )),
        }
    }

    async fn remote_list(&self, params: Value) -> Result<Value, RpcError> {
        let _: PluginRemoteListParams = parse_params(params)?;
        let on = self.experimental.now().remote_marketplace;
        let (plugins, _) =
            remote_plugins(self.sources.as_ref(), self.installed.as_ref(), on).await?;
        to_json(PluginRemoteListResult { plugins })
    }

    async fn remote_logo(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginRemoteLogoParams = parse_params(params)?;
        let Some(sources) = self.sources.clone() else {
            return Ok(Value::Null);
        };
        let (all, known) = enabled(&sources).await?;
        let read = all.iter().find(|r| r.source.id.as_str() == p.source);
        let Some(read) = read else {
            return match known.iter().any(|id| id.as_str() == p.source) {
                true => Ok(Value::Null),
                false => Err(SourceRefusal::UnknownSource { id: p.source }.into()),
            };
        };
        let state_dir = sources.store.state_dir(&read.source.id);
        let logo = read_index(&state_dir).await.and_then(|index| {
            let plugin = index.plugins.get(&p.plugin)?;
            let version = plugin.versions.iter().find(|v| v.version == p.version)?;
            version.logo.clone()
        });
        let Some(logo) = logo else {
            return Ok(Value::Null);
        };
        let Some(kind) = ImageKind::of(&logo.target) else {
            return Ok(Value::Null);
        };
        let cap = match kind {
            ImageKind::Svg => MAX_SVG,
            _ => MAX_IMAGE,
        };
        let unavailable = |e: String| {
            RpcError::new(
                codes::NOT_FOUND,
                format!("the logo cannot be read now: {e}"),
            )
        };
        let bytes = match read.healthy {
            true => {
                let client = sources
                    .checks
                    .client()
                    .map_err(|e| unavailable(e.to_string()))?;
                let (state_dir, logo) = (&state_dir, &logo);
                fetch_from_answered(&sources, &read.source, |address| async move {
                    client.logo(&address, state_dir, logo, cap).await
                })
                .await
                .map_err(|e| unavailable(e.to_string()))?
            }
            false => kept_logo(&state_dir, &logo)
                .await
                .ok_or_else(|| unavailable("its source cannot be read".into()))?,
        };
        if !kind.matches(&bytes) {
            return Err(unavailable(format!("it is not a {} file", kind.mime())));
        }
        to_json(PluginAssetResult {
            path: logo.target,
            mime: kind.mime().to_owned(),
            data: STANDARD.encode(&bytes),
        })
    }
}
