//! `plugin.sourceProbe` and `plugin.sourceAdd`: adding a source (wiki: Updates and distribution ›
//! Trust, fingerprint and badges; build step 12). Instance-wide: no workspace.
//!
//! **Probe** reads the repository's root (given, or fetched from
//! `<address>/metadata/1.root.json`), shows its fingerprint, version and expiry, tries loading
//! the repository against it with a throwaway state, and says which badge the root grants
//! ("Papote" for the catalogue's). It trusts and saves nothing.
//!
//! **Add** reads the root again and saves the source only if its fingerprint is still the one
//! the person confirmed (`root-changed` otherwise), its root in `plugin-sources/<id>/root.json`
//! first, then `sources.json`. Then every window is told `plugin.sourcesChanged` and the new
//! source is checked in the background. A local folder has no root and never a badge.
//!
//! Refusals are `-32002` with [`SourceRefusal`]: `bad-address`, `source-unreachable`,
//! `not-a-repository`, `root-changed`, `duplicate`, `name-reserved`, `bad-name`,
//! `badge-needs-confirmation`, `badge-not-allowed`. Asking for the Papote catalogue's kind is
//! `-32602`.
//!
//! **Behind `remoteMarketplace`:** while it is off, both answer `-32008` (`FeatureDisabledData`)
//! for any kind but the folder-backed ones, a local folder and an offline export
//! ([`crate::source_gate`]).

use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use crate::source_add_rpc::{
    PluginSourceAddParams, PluginSourceProbeParams, PluginSourceProbeResult,
};
use crate::source_checks::{SourceChecks, channel_of, problem_of, same_fingerprint};
use crate::sources_methods::{PluginSources, blocking};
use papote_artifacts::client::Address;
use papote_artifacts::client::probe::{RootFetchError, RootInfo, read_root};
use papote_core::plugin::grant_place::{GrantPlace, GrantedPlaces};
use papote_core::plugin::granted_roots::is_network_path;
use papote_core::plugin::install::{InstallOrigin, InstalledIndex};
use papote_core::plugin::sources::{SourceChannel, SourceId, SourceKind, check_address};
use papote_core::plugin::sources_edit::{NewSource, SourceRefusal};
use papote_core::time::Timestamp;
use papote_plugin_host::sources::SourcesRead;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The methods of this module, for the `plugin.*` dispatch.
pub(crate) const METHODS: [&str; 2] = ["plugin.sourceProbe", "plugin.sourceAdd"];

impl App {
    /// The methods of [`METHODS`].
    pub(crate) async fn call_source_add_method(
        &self,
        method: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        self.require_source_gate(method, &params).await?;
        match method {
            "plugin.sourceProbe" => self.source_probe(params).await,
            "plugin.sourceAdd" => self.source_add(params).await,
            other => Err(RpcError::new(
                codes::METHOD_NOT_FOUND,
                format!("unknown method {other}"),
            )),
        }
    }

    async fn source_probe(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginSourceProbeParams = parse_params(params)?;
        not_the_catalogue(p.kind)?;
        if p.kind == SourceKind::LocalFolder {
            return Err(SourceRefusal::NotARepository {
                message: "a local folder has no root to check: add it as it is".into(),
            }
            .into());
        }
        let sources = self.plugin_sources()?;
        let address = p.address.trim();
        let at = address_of(p.kind, address).await?;
        let root = root_of(&sources.checks, &at, p.root).await?;
        let loaded = match sources.checks.client() {
            Ok(client) => {
                let channel = channel_of(SourceChannel::Stable);
                client.try_load(&at, &root.bytes, channel).await
            }
            Err(e) => Err(e),
        };
        let (problem, message, plugin_count) = match loaded {
            Ok(count) => (None, None, Some(u32::try_from(count).unwrap_or(u32::MAX))),
            Err(e) => (Some(problem_of(&e)), Some(e.to_string()), None),
        };
        to_json(PluginSourceProbeResult {
            badge: sources.checks.root_badge(&root.info.fingerprint),
            fingerprint: root.info.fingerprint,
            root_version: root.info.version,
            root_expires: Timestamp(root.info.expires.as_millisecond()),
            fetched: root.fetched,
            suggested_name: suggested_name(&at),
            problem,
            message,
            plugin_count,
        })
    }

    async fn source_add(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginSourceAddParams = parse_params(params)?;
        not_the_catalogue(p.kind)?;
        let sources = self.plugin_sources()?;
        let address = p.address.trim().to_owned();
        let at = address_of(p.kind, &address).await?;
        let (root, root_badge, root_fingerprint) = match p.kind.is_tuf() {
            true => {
                let confirmed = p.root_fingerprint.ok_or_else(|| {
                    RpcError::new(
                        codes::INVALID_PARAMS,
                        "rootFingerprint is required: the fingerprint the person confirmed",
                    )
                })?;
                let root = root_of(&sources.checks, &at, p.root).await?;
                let found = root.info.fingerprint;
                if !same_fingerprint(&confirmed, &found) {
                    return Err(SourceRefusal::RootChanged { fingerprint: found }.into());
                }
                let badge = sources.checks.root_badge(&found);
                (Some(root.bytes), badge, Some(found))
            }
            false => (None, None, None),
        };
        let new = NewSource {
            kind: p.kind,
            name: p.name,
            address,
            root_fingerprint,
            channel: p.channel.unwrap_or_default(),
            badge: p.badge.filter(|b| !b.trim().is_empty()),
            confirm_badge: p.confirm_badge.unwrap_or(false),
            root_badge,
        };
        let (id, read) = self.save_source(&sources, new, root).await?;
        let view = read.file.view(id.as_str(), &sources.catalogue);
        let view = view.ok_or_else(|| SourceRefusal::UnknownSource { id: id.to_string() })?;
        if p.kind.is_tuf() {
            self.spawn_source_check(&sources, Some(id));
        } else if let Some(saved) = read.file.get(view.id.as_str()) {
            // A local folder: its plugins are read in place at once (build step 14).
            self.sync_local_folder(saved, true).await;
        }
        let view = crate::local_sources::local_state(view, &sources.folder_reads);
        to_json(sources.checks.with_health(view))
    }

    /// Saves `new` (its `root` written first, for a repository) in `sources.json` and tells
    /// every window `plugin.sourcesChanged`. Answers its id and the file as saved; a refusal
    /// ([`SourceRefusal`]) or a disk failure saves nothing. Its id is none an installed
    /// plugin names as where one of its versions came from, nor one a grant names as where the
    /// copy it was given to was installed from (that copy pruned, or its record rebuilt): a
    /// grant given to that copy would fit a copy installed from the new source
    /// ([`installed_source_ids`], [`granted_source_ids`]). Refused with the store's error when
    /// the grants cannot be read.
    pub(crate) async fn save_source(
        &self,
        sources: &PluginSources,
        new: NewSource,
        root: Option<Vec<u8>>,
    ) -> Result<(SourceId, SourcesRead), RpcError> {
        let granted = granted_source_ids(&self.plugins.granted_places().await?);
        let store = sources.store.clone();
        let installed = self.installed.clone();
        let saved = blocking(move || {
            let mut avoid = installed
                .map(|i| installed_source_ids(&i.store.load().index))
                .unwrap_or_default();
            avoid.extend(granted);
            store.add_avoiding(new, root.as_deref(), &avoid)
        })
        .await?;
        self.hub.plugin_sources_changed();
        Ok(saved)
    }
}

/// The ids of the sources the versions installed in `index` came from (active and kept for
/// **Undo** alike). The sources that have them keep them (the built-in one's `built-in`, the
/// Papote catalogue's `papote` included); only a new source avoids them.
pub(crate) fn installed_source_ids(index: &InstalledIndex) -> Vec<SourceId> {
    (index.plugins.values())
        .flat_map(|p| p.versions.values())
        .filter_map(|v| match &v.origin {
            InstallOrigin::Source { id, .. } => SourceId::parse(id).ok(),
            _ => None,
        })
        .collect()
}

/// The ids of the sources the copies `granted` records were installed from, in any workspace.
pub(crate) fn granted_source_ids(granted: &GrantedPlaces) -> Vec<SourceId> {
    (granted.values().flatten())
        .filter_map(|place| match place {
            GrantPlace::Installed {
                origin: InstallOrigin::Source { id, .. },
            } => SourceId::parse(id).ok(),
            _ => None,
        })
        .collect()
}

/// The Papote catalogue is built in: it is never probed or added.
fn not_the_catalogue(kind: SourceKind) -> Result<(), RpcError> {
    match kind {
        SourceKind::PapoteCatalogue => Err(RpcError::new(
            codes::INVALID_PARAMS,
            "the Papote catalogue is built in: it cannot be added",
        )),
        _ => Ok(()),
    }
}

/// `address` as a repository of `kind`: an https URL, or a folder that is there.
pub(crate) async fn address_of(kind: SourceKind, address: &str) -> Result<Address, SourceRefusal> {
    let bad = |message: String| SourceRefusal::BadAddress { message };
    // Before any file system call: touching `\\host\share` makes Windows send NTLM
    // credentials to that host.
    if kind.address_is_folder() && is_network_path(address) {
        return Err(bad(format!(
            r"the folder {address:?} is a \\?\ or network (UNC) path, which is not accepted"
        )));
    }
    check_address(kind, address).map_err(bad)?;
    if !kind.address_is_folder() {
        return Address::url(address).map_err(|e| bad(e.to_string()));
    }
    let folder = PathBuf::from(address);
    match tokio::fs::metadata(&folder).await {
        Ok(m) if m.is_dir() => Ok(Address::Folder(folder)),
        Ok(_) => Err(bad(format!("{address} is a file, not a folder"))),
        Err(e) => Err(bad(format!("there is no folder {address}: {e}"))),
    }
}

/// A root read for the person to confirm.
struct ReadRoot {
    bytes: Vec<u8>,
    info: RootInfo,
    fetched: bool,
}

/// The root `given` as text, or the one the address serves now.
async fn root_of(
    checks: &SourceChecks,
    at: &Address,
    given: Option<String>,
) -> Result<ReadRoot, SourceRefusal> {
    let (bytes, fetched) = match given {
        Some(text) => (text.into_bytes(), false),
        None => {
            let client = checks
                .client()
                .map_err(|e| SourceRefusal::SourceUnreachable {
                    message: e.to_string(),
                })?;
            (client.fetch_root(at).await.map_err(refusal)?, true)
        }
    };
    let info = read_root(&bytes).map_err(refusal)?;
    Ok(ReadRoot {
        bytes,
        info,
        fetched,
    })
}

fn refusal(e: RootFetchError) -> SourceRefusal {
    match e {
        RootFetchError::Unreachable(message) => SourceRefusal::SourceUnreachable { message },
        RootFetchError::NotARepository(message) => SourceRefusal::NotARepository { message },
    }
}

/// A name for the form to start from: the host without `www.`, or the folder's own name.
fn suggested_name(at: &Address) -> String {
    let name = match at {
        Address::Https(url) => url
            .host_str()
            .map(|h| h.strip_prefix("www.").unwrap_or(h).to_owned()),
        Address::Folder(dir) => Path::new(dir)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned()),
    };
    name.filter(|n| !n.is_empty())
        .unwrap_or_else(|| "New source".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_suggested_name_is_the_host_or_the_folder() {
        let url = Address::url("https://www.plugins.globex.example/papote").unwrap();
        assert_eq!(suggested_name(&url), "plugins.globex.example");
        let folder = Address::Folder(PathBuf::from("/exports/acme-plugins"));
        assert_eq!(suggested_name(&folder), "acme-plugins");
        assert_eq!(
            suggested_name(&Address::Folder(PathBuf::from("/"))),
            "New source"
        );
    }
}
