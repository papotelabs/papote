//! `plugin.sources`, `plugin.sourceCheck`, `plugin.sourceUpdate`, `plugin.sourceMove`,
//! `plugin.sourceRemove` and `plugin.updateSettings`: the saved sources of the Marketplace and
//! the plugin update settings, in `<app data>/plugins/sources.json` (wiki: Updates and
//! distribution › Sources and the remote catalogue). Instance-wide: no workspace.
//!
//! Each change is written before it is answered, then every window is told
//! `plugin.sourcesChanged` and reads `plugin.sources` again. A refusal is `-32002` with
//! [`SourceRefusal`] (`unknown-source`, `built-in`, `name-reserved`, `bad-name`,
//! `badge-needs-confirmation`); a disk failure is `-32603`, and nothing was changed.
//!
//! Adding one is [`crate::source_add_methods`]. Reading a source is [`crate::source_checks`]:
//! `plugin.sourceCheck` starts it and answers at once; turning a source on or changing its
//! channel checks it again. The rows lay what the last
//! check found over what `sources.json` keeps.
//!
//! **Behind `remoteMarketplace`** (Settings › Experimental): while it is off, only the saved
//! folder-backed sources (local folders and offline exports) are listed, changed and checked,
//! and `updateSettings` and Check now over every source answer `-32008`
//! (`FeatureDisabledData`) ([`crate::source_gate`]).

use crate::builtin_source::BUILT_IN_ID;
use crate::error_data::data;
use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use crate::source_checks::{CheckJob, SourceChecks};
use crate::source_gate::usable_while_off;
use crate::sources_rpc::{
    PluginSourceCheckParams, PluginSourceCheckResult, PluginSourceMoveParams,
    PluginSourceMoveResult, PluginSourceRemoveParams, PluginSourceRemoveResult,
    PluginSourceUpdateParams, PluginSourcesParams, PluginUpdateSettingsParams,
};
use papote_core::plugin::install::InstallOrigin;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::sources::SourceId;
use papote_core::plugin::sources_edit::{PluginUpdateSettingsChange, SourceChange, SourceRefusal};
use papote_core::plugin::sources_view::{CatalogueConfig, PluginSourcesResult};
use papote_plugin_host::sources::{SourcesError, SourcesRead, SourcesStore};
use serde_json::Value;
use std::sync::Arc;

/// The methods of this module, for the `plugin.*` dispatch.
pub(crate) const METHODS: [&str; 6] = [
    "plugin.sources",
    "plugin.sourceCheck",
    "plugin.sourceUpdate",
    "plugin.sourceMove",
    "plugin.sourceRemove",
    "plugin.updateSettings",
];

/// The saved sources and the Papote catalogue this build trusts.
#[derive(Debug, Clone)]
pub struct PluginSources {
    /// `<app data>/plugins/sources.json` and `<app data>/plugin-sources/`.
    pub store: Arc<SourcesStore>,
    /// The catalogue's address and root ([`crate::catalogue::catalogue`]).
    pub catalogue: CatalogueConfig,
    /// The reader of the sources and what the last checks found.
    pub checks: Arc<SourceChecks>,
    /// The update offers last announced (`plugin.updatesChanged`).
    pub updates: Arc<crate::updates_methods::UpdateWatch>,
    /// The auto-update policy at work ([`crate::auto_updates`]).
    pub auto: Arc<crate::auto_updates::AutoUpdates>,
    /// The experimental flags: the checks run only while `remoteMarketplace` is on, the offers
    /// are worked out only while plugin updates are. [`Self::new`] gives every flag off;
    /// [`crate::app`] replaces it with the server's own.
    pub experimental: Arc<crate::experimental::Experimental>,
    /// The local plugin folders the command line gives (`--plugins-dir`, a debug build's
    /// `plugins/`), listed as derived rows of `plugin.sources`
    /// ([`crate::local_sources::derived_rows`]). Empty unless the binary sets it.
    pub command_line: Vec<std::path::PathBuf>,
    /// When each local folder was last read, for its row's `lastChecked`: the binary records
    /// the start's read, a Reload or a folder added or turned on records its own.
    pub folder_reads: Arc<crate::local_sources::FolderReads>,
}

impl PluginSources {
    /// The sources of `store`, read with Papote's own https transport.
    pub fn new(store: Arc<SourcesStore>, catalogue: CatalogueConfig) -> Self {
        Self {
            store,
            checks: Arc::new(SourceChecks::new(catalogue.root.as_deref())),
            catalogue,
            updates: Arc::default(),
            auto: Arc::default(),
            experimental: Arc::default(),
            command_line: Vec::new(),
            folder_reads: Arc::default(),
        }
    }
}

impl From<SourceRefusal> for RpcError {
    fn from(e: SourceRefusal) -> Self {
        RpcError {
            code: codes::CONFLICT,
            message: e.to_string(),
            data: data(&e),
        }
    }
}

impl From<SourcesError> for RpcError {
    fn from(e: SourcesError) -> Self {
        match e {
            SourcesError::Refused(r) => r.into(),
            SourcesError::Disk(_) => RpcError::new(codes::INTERNAL, e.to_string()),
        }
    }
}

/// Runs `job` on the blocking threads (the store reads and writes files), and logs the
/// warnings of the read it made.
pub(crate) async fn blocking<T: Send + 'static>(
    job: impl FnOnce() -> Result<(T, SourcesRead), SourcesError> + Send + 'static,
) -> Result<(T, SourcesRead), RpcError> {
    let (out, read) = tokio::task::spawn_blocking(job)
        .await
        .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))??;
    for w in &read.warnings {
        eprintln!("papote-server: plugin sources: {w}");
    }
    Ok((out, read))
}

impl App {
    pub(crate) fn plugin_sources(&self) -> Result<PluginSources, RpcError> {
        self.sources.clone().ok_or_else(|| {
            RpcError::new(
                codes::INTERNAL,
                "this server has no app data folder to keep plugin sources in",
            )
        })
    }

    /// The methods of [`METHODS`].
    pub(crate) async fn call_sources_method(
        &self,
        method: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        self.require_source_gate(method, &params).await?;
        match method {
            "plugin.sources" => self.sources_list(params).await,
            "plugin.sourceCheck" => self.source_check(params).await,
            "plugin.sourceUpdate" => self.source_update(params).await,
            "plugin.sourceMove" => self.source_move(params).await,
            "plugin.sourceRemove" => self.source_remove(params).await,
            "plugin.updateSettings" => self.update_settings(params).await,
            other => Err(RpcError::new(
                codes::METHOD_NOT_FOUND,
                format!("unknown method {other}"),
            )),
        }
    }

    async fn sources_list(&self, params: Value) -> Result<Value, RpcError> {
        let _: PluginSourcesParams = parse_params(params)?;
        let sources = self.plugin_sources()?;
        let store = sources.store.clone();
        let ((), read) = blocking(move || Ok(((), store.read()))).await?;
        let remote_on = self.experimental.now().remote_marketplace;
        let views = read.file.views(&sources.catalogue).into_iter();
        let listed = views.filter(|v| remote_on || usable_while_off(v.kind));
        let mut rows: Vec<_> = listed.map(|v| sources.checks.with_health(v)).collect();
        // A local folder is never checked as a repository: its state is read from the disk, and
        // the command line's folders follow the saved sources as derived rows (build step 14).
        let file = read.file.clone();
        let dirs = sources.command_line.clone();
        let reads = sources.folder_reads.clone();
        rows = tokio::task::spawn_blocking(move || {
            rows = rows
                .into_iter()
                .map(|v| crate::local_sources::local_state(v, &reads))
                .collect();
            rows.extend(crate::local_sources::derived_rows(&dirs, &file, &reads));
            rows
        })
        .await
        .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?;
        to_json(&PluginSourcesResult {
            sources: rows,
            updates: read.file.updates,
        })
    }

    async fn source_update(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginSourceUpdateParams = parse_params(params)?;
        let sources = self.plugin_sources()?;
        let store = sources.store.clone();
        let id = p.id.clone();
        let recheck = p.enabled == Some(true) || p.channel.is_some();
        let change = SourceChange {
            name: p.name,
            enabled: p.enabled,
            channel: p.channel,
            badge: p.badge,
            confirm_badge: p.confirm_badge.unwrap_or(false),
        };
        let folder_before = self.local_folder_of(&sources, &p.id).await;
        let ((), read) = blocking(move || store.change(|f| f.update(&id, change))).await?;
        self.hub.plugin_sources_changed();
        self.spawn_announce_updates();
        // A local folder turned on or off brings its plugins in or takes them out.
        if let (Some(before), Some(now)) = (folder_before, read.file.get(&p.id))
            && before.enabled != now.enabled
        {
            self.sync_local_folder(now, now.enabled).await;
        }
        let view = read.file.view(&p.id, &sources.catalogue);
        let view = view.ok_or(SourceRefusal::UnknownSource { id: p.id })?;
        if recheck {
            self.spawn_source_check(&sources, Some(view.id.clone()));
        }
        to_json(sources.checks.with_health(view))
    }

    async fn source_check(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginSourceCheckParams = parse_params(params)?;
        let sources = self.plugin_sources()?;
        let only = match p.id {
            Some(id) => {
                let store = sources.store.clone();
                let ((), read) = blocking(move || Ok(((), store.read()))).await?;
                let source = read.file.get(&id);
                Some(
                    source
                        .ok_or(SourceRefusal::UnknownSource { id })?
                        .id
                        .clone(),
                )
            }
            None => None,
        };
        self.spawn_source_check(&sources, only);
        to_json(PluginSourceCheckResult {})
    }

    /// Checks the enabled sources, or only `only`, in the background.
    pub(crate) fn spawn_source_check(&self, sources: &PluginSources, only: Option<SourceId>) {
        tokio::spawn(self.check_job(sources).run(only));
    }

    /// A check of `sources`, which tells every window and works the update offers out again.
    pub(crate) fn check_job(&self, sources: &PluginSources) -> CheckJob {
        CheckJob {
            sources: sources.clone(),
            hub: self.hub.clone(),
            installed: self.installed.clone(),
            clock: self.clock.clone(),
            background: self.background.clone(),
        }
    }

    /// Fills what the last run left (each source's last index),
    /// then checks at start and daily as the settings say, in the background: for the server's
    /// start, never delaying it. Nothing without an app data folder.
    pub async fn start_source_checks(&self) {
        let Some(sources) = self.sources.clone() else {
            return;
        };
        let store = sources.store.clone();
        if let Ok(read) = tokio::task::spawn_blocking(move || store.read()).await {
            let ids = read.file.order();
            sources.checks.preload(&sources.store, &ids).await;
            // The built-in source is a folder of the installation: read at once, whatever
            // `remoteMarketplace` says (a check of one folder source never needs it).
            if read.file.get(BUILT_IN_ID).is_some_and(|s| s.enabled) {
                self.spawn_source_check(&sources, SourceId::parse(BUILT_IN_ID).ok());
            }
        }
        self.check_job(&sources).schedule();
    }

    async fn source_move(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginSourceMoveParams = parse_params(params)?;
        let store = self.plugin_sources()?.store;
        let ((), read) =
            blocking(move || store.change(|f| f.move_before(&p.id, p.before.as_deref()))).await?;
        self.hub.plugin_sources_changed();
        to_json(&PluginSourceMoveResult {
            order: read.file.order(),
        })
    }

    async fn source_remove(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginSourceRemoveParams = parse_params(params)?;
        let store = self.plugin_sources()?.store;
        let (removed, read) = blocking(move || store.remove(&p.id)).await?;
        self.hub.plugin_sources_changed();
        if removed.enabled {
            self.sync_local_folder(&removed, false).await;
        }
        self.spawn_announce_updates();
        let installed_from = self.installed_from(&removed.id).await?;
        to_json(&PluginSourceRemoveResult {
            installed_from,
            warnings: read.warnings,
        })
    }

    async fn update_settings(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginUpdateSettingsParams = parse_params(params)?;
        let sources = self.plugin_sources()?;
        let store = sources.store.clone();
        let change = PluginUpdateSettingsChange {
            policy: p.policy,
            check_at_start: p.check_at_start,
            check_daily: p.check_daily,
        };
        let (updates, _) = blocking(move || {
            store.change(|f| {
                f.updates = f.updates.with(change);
                Ok(f.updates)
            })
        })
        .await?;
        self.hub.plugin_sources_changed();
        // A more permissive policy applies the offers already there, and changes which offers
        // are marked `automatic` (D22): the offers are worked out again and announced if so.
        self.spawn_announce_updates();
        to_json(updates)
    }

    /// The installed plugins whose active version came from the source `id`.
    async fn installed_from(&self, id: &SourceId) -> Result<Vec<PluginId>, RpcError> {
        let Some(installed) = self.installed.clone() else {
            return Ok(Vec::new());
        };
        let loaded = tokio::task::spawn_blocking(move || installed.store.load())
            .await
            .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?;
        let from_it = |origin: &InstallOrigin| matches!(origin, InstallOrigin::Source { id: from, .. } if from == id.as_str());
        Ok(loaded
            .index
            .plugins
            .into_iter()
            .filter(|(_, p)| {
                p.versions
                    .get(&p.active)
                    .is_some_and(|v| from_it(&v.origin))
            })
            .map(|(plugin, _)| plugin)
            .collect())
    }
}
