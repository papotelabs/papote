//! `plugin.sourcePlan`: planning an install from a source (wiki: Updates and distribution ›
//! Installing from a source). Instance-wide: no workspace.
//!
//! 1. The source must be saved, a TUF repository, and on. A row that is a problem (unreachable,
//!    expired, untrusted) is checked again first ([`App::recheck`]): it recovers, and the plan
//!    goes on, or it is refused with the problem found now. Off and not configured are refused
//!    at once.
//! 2. It is loaded and verified afresh ([`papote_artifacts::client::SourceClient::open`]), so
//!    a version yanked or signatures expired since the last check are seen. A failure here
//!    refuses the plan and checks the source again in the background, so its row says why.
//! 3. The version is picked ([`pick_version`]); its package is streamed into a candidate folder
//!    under `plugin-incoming/`, its length and SHA-256 checked against the signed targets as it
//!    arrives, one over [`papote_plugin_host::installed::MAX_PACKAGE_BYTES`] refused unread.
//! 4. The zip is read as a picked one is, with the origin `source { id, keyFingerprint }`; its
//!    `plugin.json` must name the target's id and version (`package-mismatch`).
//! 5. It is planned with the record's `papote` range and kept as a file's plan:
//!    `plugin.install { planId }`, `plugin.undoInstall` and `plugin.uninstall` are unchanged.
//!    The answer's `source` names the publisher and the review of that record ([`vouched`]),
//!    never the manifest's.
//!
//! **A file install is replaced only on request**: this method is that request
//! (the store page's **Install from <source>…**); nothing calls it on its own. The answer's
//! `replacesOrigin` lets the confirmation say a file install is being switched.
//!
//! **Install and add** needs nothing here: the shell runs `plugin.install`, then
//! `plugin.addPlan`, and `plugin.add` at once when that plan asks for nothing the install view
//! did not show.
//!
//! **Behind `remoteMarketplace`:** while it is off, `plugin.sourcePlan` answers `-32008`
//! (`FeatureDisabledData`) for a remote source; a local folder's goes on, to step 1's
//! `not-offered` (not a TUF repository), as with the flag on ([`crate::source_gate`]). A plan
//! made before stays confirmable, as any kept plan.

use crate::catalogue_mirrors::read_verified;
use crate::install_methods::{PAPOTE_VERSION, blocking, refused, scope};
use crate::install_pending::Pending;
use crate::methods::App;
use crate::remote_read::trusts_reviewed;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use crate::source_checks::{channel_of, trusted_root};
use crate::source_install_rpc::{PlanSource, PluginSourcePlanParams, PluginSourcePlanResult};
use crate::sources_methods::PluginSources;
use papote_artifacts::client::SourceRequest;
use papote_artifacts::client::download::{DownloadError, Opened};
use papote_artifacts::client::index::{IndexedCard, IndexedVersion};
use papote_artifacts::client::problem::SourceError;
use papote_core::background::{BackgroundBegin, PapotePart};
use papote_core::plugin::install::InstallOrigin;
use papote_core::plugin::install_package::{InstallRefusalData, PackageRefusal};
use papote_core::plugin::source_install::{
    SourceOffer, SourcePlanRefusal, check_package, is_problem, pick_version, refusal_for_state,
};
use papote_core::plugin::sources::{SavedSource, SourceId};
use papote_core::plugin::sources_edit::SourceRefusal;
use papote_core::plugin::sources_view::SourceView;
use papote_plugin_host::installed::Download;
use serde_json::Value;

/// A plan from a source, not kept yet: the package and plan, who vouches for it, and the
/// origin of the version it replaces.
pub(crate) struct SourcePlanned {
    /// The package read and its plan, as `plugin.install` applies them.
    pub pending: Pending,
    /// The source, as the confirmation names it.
    pub source: PlanSource,
    /// The origin of the installed version it replaces, if any.
    pub replaces_origin: Option<InstallOrigin>,
}

/// The methods of this module, for the `plugin.*` dispatch.
pub(crate) const METHODS: [&str; 1] = ["plugin.sourcePlan"];

impl From<SourcePlanRefusal> for RpcError {
    fn from(e: SourcePlanRefusal) -> Self {
        refused(e.to_string(), InstallRefusalData::Source(e))
    }
}

impl App {
    /// The methods of [`METHODS`].
    pub(crate) async fn call_source_install_method(
        &self,
        method: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        self.require_source_gate(method, &params).await?;
        match method {
            "plugin.sourcePlan" => self.plugin_source_plan(params).await,
            other => Err(RpcError::new(
                codes::METHOD_NOT_FOUND,
                format!("unknown method {other}"),
            )),
        }
    }

    async fn plugin_source_plan(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginSourcePlanParams = parse_params(params)?;
        let planned = self.source_plan(&p).await?;
        to_json(&PluginSourcePlanResult {
            plan: self.keep_plan(
                planned.pending.package,
                planned.pending.plan,
                planned.pending.papote_range,
            ),
            source: planned.source,
            replaces_origin: planned.replaces_origin,
        })
    }

    /// Downloads and plans `p` (steps 1 to 5 of the module) without keeping the plan: the
    /// auto-update policy applies it at once, `plugin.sourcePlan` keeps it for the person.
    pub(crate) async fn source_plan(
        &self,
        p: &PluginSourcePlanParams,
    ) -> Result<SourcePlanned, RpcError> {
        let installed = self.installed_plugins()?;
        let sources = self
            .sources
            .clone()
            .ok_or_else(|| RpcError::new(codes::INTERNAL, "this server has no plugin sources"))?;
        let (source, view) = installable(&sources, &p.source, &p.plugin).await?;
        // In the tray while the package is fetched, verified and planned.
        let _shown = self.in_background(
            BackgroundBegin::papote(PapotePart::Server, "Downloading a plugin")
                .with_detail(format!("{} from {}", p.plugin, view.name)),
        );
        if is_problem(view.state) {
            self.recheck(&sources, &source.id).await?;
        }
        let opened = match self.open(&sources, &source).await {
            Ok(opened) => opened,
            Err(e) => {
                self.check_again(&sources, &source.id);
                return Err(class(&source.id, e).into());
            }
        };
        let picked = picked(&source.id, &opened, p)?;
        // From the record just verified, before the package is read: never its manifest.
        let (publisher, reviewed) = vouched(&source, &picked.card);
        let download = blocking({
            let incoming = installed.incoming.clone();
            move || Ok(incoming.download()?)
        })
        .await?;
        let max = installed.incoming.limits().bytes;
        let fetched = opened
            .download(&picked.package, &download.zip_path(), max)
            .await;
        if let Err(e) = fetched {
            drop_off_thread(download);
            return Err(match e {
                DownloadError::TooLarge { limit, .. } => PackageRefusal::TooLarge { limit }.into(),
                DownloadError::Source(e) => class(&source.id, e).into(),
                DownloadError::Local { .. } => RpcError::new(codes::INTERNAL, e.to_string()),
            });
        }
        let origin = InstallOrigin::Source {
            id: source.id.to_string(),
            key_fingerprint: opened.root_fingerprint.clone(),
        };
        let (found, local) = (self.plugins.found(), installed.local.now());
        let (plugin, version, range) = (p.plugin.clone(), picked.version.clone(), picked.papote);
        let (package, plan, replaces_origin, range) = blocking(move || {
            let package = installed.incoming.read_download(download, origin)?;
            let m = &package.manifest;
            check_package(&plugin, &version, m.id.as_str(), &m.version)?;
            let scope = scope(&found, &local, range.as_deref());
            let plan = installed.store.plan(&package.candidate, &scope)?;
            let replaces_origin = installed
                .store
                .record(&plugin)
                .and_then(|r| r.active_version().map(|v| v.origin.clone()));
            Ok((package, plan, replaces_origin, range))
        })
        .await?;
        // A local copy holding the id is a problem the confirmation shows, and the auto-update
        // policy leaves to the person.
        let plan = self.with_local_copy(plan);
        Ok(SourcePlanned {
            pending: Pending {
                package,
                plan,
                papote_range: range,
            },
            source: PlanSource {
                id: source.id,
                name: view.name,
                badge: view.badge,
                key_fingerprint: opened.root_fingerprint,
                publisher,
                reviewed,
            },
            replaces_origin,
        })
    }

    /// Loads and verifies `source` now, from the first of its addresses that answers; the
    /// package is then downloaded from that one.
    async fn open(
        &self,
        sources: &PluginSources,
        source: &SavedSource,
    ) -> Result<Opened, SourceError> {
        let client = sources.checks.client()?;
        let state_dir = sources.store.state_dir(&source.id);
        let root = match source.is_catalogue() {
            true => sources.catalogue.root.clone().unwrap_or_default(),
            false => trusted_root(source, &state_dir).await?,
        };
        let (root, state_dir) = (&root, &state_dir);
        read_verified(sources, source, |address| async move {
            client
                .open(SourceRequest {
                    address: &address,
                    root,
                    state_dir,
                    channel: channel_of(source.channel),
                })
                .await
        })
        .await
    }

    /// Checks a source whose row is a problem again, now: the check records the result (the row
    /// turns `ok` and `plugin.sourcesChanged` goes out when it works). Refuses with the problem
    /// the row has afterwards, if it still has one.
    async fn recheck(&self, sources: &PluginSources, id: &SourceId) -> Result<(), RpcError> {
        self.check_job(sources).run(Some(id.clone())).await;
        let (source, view) = row(sources, id.as_str()).await?;
        match refusal_for_state(&source.id, view.state, view.message.as_deref()) {
            Some(why) => Err(why.into()),
            None => Ok(()),
        }
    }

    /// Checks `id` again in the background, so its row shows what a plan just met.
    fn check_again(&self, sources: &PluginSources, id: &SourceId) {
        tokio::spawn(self.check_job(sources).run(Some(id.clone())));
    }
}

/// The saved source `id` and its row, when `plugin` may be installed from it.
async fn installable(
    sources: &PluginSources,
    id: &str,
    plugin: &str,
) -> Result<(SavedSource, SourceView), RpcError> {
    let (source, view) = row(sources, id).await?;
    if !is_problem(view.state)
        && let Some(why) = refusal_for_state(&source.id, view.state, view.message.as_deref())
    {
        return Err(why.into());
    }
    if !source.kind.is_tuf() {
        return Err(SourcePlanRefusal::NotOffered {
            source_id: source.id,
            plugin: plugin.to_owned(),
            version: None,
        }
        .into());
    }
    Ok((source, view))
}

/// The saved source `id` and its row as it is now.
async fn row(sources: &PluginSources, id: &str) -> Result<(SavedSource, SourceView), RpcError> {
    let store = sources.store.clone();
    let read = tokio::task::spawn_blocking(move || store.read())
        .await
        .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?;
    let unknown = || SourceRefusal::UnknownSource { id: id.to_owned() };
    let source = read.file.get(id).cloned().ok_or_else(unknown)?;
    let view = read.file.view(id, &sources.catalogue).ok_or_else(unknown)?;
    Ok((source, sources.checks.with_health(view)))
}

/// The version the plan takes, from what the source offers now.
fn picked(
    source: &SourceId,
    opened: &Opened,
    p: &PluginSourcePlanParams,
) -> Result<IndexedVersion, SourcePlanRefusal> {
    let entry = opened.plugins.get(&p.plugin);
    let versions = entry.map(|e| e.versions.as_slice()).unwrap_or_default();
    let yanked = entry.map(|e| e.yanked.as_slice()).unwrap_or_default();
    let offers: Vec<SourceOffer> = versions
        .iter()
        .map(|v| SourceOffer {
            version: v.version.clone(),
            papote: v.papote.clone(),
        })
        .collect();
    let wanted = p.version.as_deref();
    let version = pick_version(source, &p.plugin, &offers, yanked, wanted, PAPOTE_VERSION)?;
    versions
        .iter()
        .find(|v| v.version == version)
        .cloned()
        .ok_or_else(|| SourcePlanRefusal::NotOffered {
            source_id: source.clone(),
            plugin: p.plugin.clone(),
            version: Some(version),
        })
}

/// Who vouches for a version `source` signed, as its plan's confirmation names it: the publisher
/// of `card`, its signed record (blank: none), never the package's manifest; and the review,
/// kept only from the source whose review it is ([`trusts_reviewed`], the listing's rule).
fn vouched(source: &SavedSource, card: &IndexedCard) -> (Option<String>, bool) {
    let publisher = card.publisher.clone().filter(|p| !p.trim().is_empty());
    (publisher, trusts_reviewed(source) && card.reviewed)
}

/// The refusal a source's error is shown as.
fn class(source: &SourceId, e: SourceError) -> SourcePlanRefusal {
    let source_id = source.clone();
    match e {
        SourceError::Unreachable(message) => {
            SourcePlanRefusal::SourceUnreachable { source_id, message }
        }
        SourceError::Expired { message, .. } => {
            SourcePlanRefusal::SourceExpired { source_id, message }
        }
        SourceError::Untrusted(message) => {
            SourcePlanRefusal::SourceUntrusted { source_id, message }
        }
    }
}

/// Removes a download's candidate folder on the blocking threads.
fn drop_off_thread(download: Download) {
    tokio::task::spawn_blocking(move || drop(download));
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::plugin::sources::SourceKind;

    fn card(publisher: Option<&str>, reviewed: bool) -> IndexedCard {
        IndexedCard {
            publisher: publisher.map(str::to_owned),
            reviewed,
            ..IndexedCard::default()
        }
    }

    #[test]
    fn the_review_is_kept_only_from_the_papote_catalogue() {
        let catalogue = SavedSource::catalogue();
        let signed = card(Some("Acme"), true);
        assert_eq!(vouched(&catalogue, &signed), (Some("Acme".into()), true));
        assert!(!vouched(&catalogue, &card(Some("Acme"), false)).1);
        for kind in [
            SourceKind::CompanyCopy,
            SourceKind::CommunityRegistry,
            SourceKind::OfflineExport,
            SourceKind::LocalFolder,
        ] {
            let mut other = SavedSource::catalogue();
            other.kind = kind;
            other.id = SourceId::parse("acme").expect("a valid id");
            assert_eq!(vouched(&other, &signed), (Some("Acme".into()), false));
        }
    }

    #[test]
    fn a_blank_signed_publisher_is_none() {
        let catalogue = SavedSource::catalogue();
        for blank in ["", "  "] {
            assert_eq!(vouched(&catalogue, &card(Some(blank), false)).0, None);
        }
        assert_eq!(vouched(&catalogue, &card(None, true)).0, None);
    }
}
