//! `plugin.updates` and `plugin.updatesChanged`: the updates the installed plugins' own
//! sources offer (wiki: Updates and distribution › Updates and the policy). Instance-wide.
//!
//! **What is read:** the same as `plugin.remoteList` ([`crate::remote_read`]): each enabled
//! source's last verified index and `installed.json`; the offers are the core's
//! [`update_offers`]. Nothing is fetched here; after each working out, the auto-update policy
//! is woken ([`crate::auto_updates`]).
//!
//! **When the offers are worked out again** ([`announce_updates`]): when a source check ends,
//! after an install, an Undo or an uninstall, and after a source is changed, moved, removed or
//! added. Every window is told `plugin.updatesChanged { count }` only when the set differs from
//! the last one worked out (one notification per piece of news): a check that finds the same
//! offers says nothing.
//!
//! **Behind `updates`** (Settings › Experimental), whatever `remoteMarketplace` says: while
//! `updates` is on the enabled sources are checked for them ([`crate::source_checks`]). While it
//! is off `plugin.updates` answers no offers (`offers: []`, `withdrawn: []`, `checkedAt: null`)
//! and the offers worked out again are none: turning it off announces `count: 0` if there were
//! some, and the auto-update policy does nothing.

use crate::auto_updates::policy;
use crate::hub::Hub;
use crate::installed_methods::InstalledPlugins;
use crate::methods::App;
use crate::remote_read::{installed_now, read_listing};
use crate::rpc::{RpcError, codes, parse_params, to_json};
use crate::sources_methods::PluginSources;
use papote_core::plugin::auto_update::mark_automatic;
use papote_core::plugin::remote::Listing;
use papote_core::plugin::updates::{
    PluginUpdatesChanged, PluginUpdatesParams, PluginUpdatesResult, UpdateOffer, WithdrawnVersion,
    update_offers, withdrawn_versions,
};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The methods of this module, for the `plugin.*` dispatch.
pub(crate) const METHODS: [&str; 1] = ["plugin.updates"];

/// The offers and withdrawn versions last announced, so a check that finds the same ones says
/// nothing.
#[derive(Debug, Default)]
pub struct UpdateWatch {
    last: Mutex<(Vec<UpdateOffer>, Vec<WithdrawnVersion>, bool)>,
    /// The check at start ended or will not run (D21), one way for the life of the server.
    settled: AtomicBool,
}

impl UpdateWatch {
    /// Keeps `offers`, `withdrawn` and whether the start check settled as the last state; the
    /// `count` to announce (offers plus withdrawn versions) when any differs from before.
    fn changed(&self, offers: Vec<UpdateOffer>, withdrawn: Vec<WithdrawnVersion>) -> Option<u32> {
        let settled = self.settled();
        // A panic while holding it leaves a whole triple.
        let mut last = self.last.lock().unwrap_or_else(|p| p.into_inner());
        if last.0 == offers && last.1 == withdrawn && last.2 == settled {
            return None;
        }
        let count = u32::try_from(offers.len() + withdrawn.len()).unwrap_or(u32::MAX);
        *last = (offers, withdrawn, settled);
        Some(count)
    }

    /// Whether the check at start has ended, or none will run.
    pub fn settled(&self) -> bool {
        self.settled.load(Ordering::SeqCst)
    }

    /// Notes that the check at start ended, or that none will run.
    pub(crate) fn settle(&self) {
        self.settled.store(true, Ordering::SeqCst);
    }
}

impl App {
    /// The methods of [`METHODS`].
    pub(crate) async fn call_updates_method(
        &self,
        method: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        match method {
            "plugin.updates" => {
                let _: PluginUpdatesParams = parse_params(params)?;
                let on = self.experimental.now().plugin_updates();
                let Some(sources) = self.sources.as_ref().filter(|_| on) else {
                    return to_json(nothing_while_off());
                };
                to_json(offers_now(sources, self.installed.as_ref()).await?)
            }
            other => Err(RpcError::new(
                codes::METHOD_NOT_FOUND,
                format!("unknown method {other}"),
            )),
        }
    }

    /// Works the offers out again in the background, and tells every window when they changed.
    pub(crate) fn spawn_announce_updates(&self) {
        let Some(sources) = self.sources.clone() else {
            return;
        };
        let installed = self.installed.clone();
        let hub = self.hub.clone();
        tokio::spawn(async move { announce_updates(&sources, installed.as_ref(), &hub).await });
    }
}

/// The offers as the sources' last indexes and `installed.json` say now.
pub(crate) async fn offers_now(
    sources: &PluginSources,
    installed: Option<&InstalledPlugins>,
) -> Result<PluginUpdatesResult, RpcError> {
    // Offers need `updates` (`plugin_updates`), which reads every enabled source, network ones
    // included, whatever `remoteMarketplace` says.
    let policy = policy(sources).await;
    let read = read_listing(sources, true).await?;
    let (index, local) = installed_now(installed).await?;
    let listing = Listing {
        sources: &read.sources,
        installed: &index,
        local: &local,
        papote_version: crate::PAPOTE_VERSION,
    };
    let mut offers = update_offers(&listing);
    // D22: the offers the server will apply itself, so the shell does not announce them.
    mark_automatic(&mut offers, policy, |o| sources.auto.was_left(o));
    Ok(PluginUpdatesResult {
        offers,
        withdrawn: withdrawn_versions(&listing),
        checked_at: read.checked_at,
        settled: sources.updates.settled(),
    })
}

/// What `plugin.updates` answers while a flag keeps plugin updates off: nothing, and nothing
/// more to wait for.
fn nothing_while_off() -> PluginUpdatesResult {
    PluginUpdatesResult {
        settled: true,
        ..PluginUpdatesResult::default()
    }
}

/// Works the offers out and sends `plugin.updatesChanged` when they differ from the last set.
pub(crate) async fn announce_updates(
    sources: &PluginSources,
    installed: Option<&InstalledPlugins>,
    hub: &Arc<Hub>,
) {
    let now = match sources.experimental.now().plugin_updates() {
        true => offers_now(sources, installed).await,
        // Off: no offers, so the windows that showed some hear the count drop to none.
        false => Ok(nothing_while_off()),
    };
    match now {
        Ok(now) => {
            if let Some(count) = sources.updates.changed(now.offers, now.withdrawn) {
                hub.plugin_updates_changed(&PluginUpdatesChanged { count });
            }
        }
        Err(e) => eprintln!("papote-server: plugin updates: {}", e.message),
    }
    // The policy looks at the offers as they are now, changed or not.
    sources.auto.wake();
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::plugin::names::PluginId;
    use papote_core::plugin::sources::SourceId;
    use papote_core::plugin::updates::UpdateChange;

    fn offer(version: &str) -> UpdateOffer {
        UpdateOffer {
            plugin: PluginId::parse("notes").unwrap(),
            installed: "1.0.0".into(),
            offered: version.into(),
            source: SourceId::parse("acme").unwrap(),
            security: false,
            change: UpdateChange::Patch,
            active_yanked: false,
            automatic: false,
        }
    }

    #[test]
    fn only_a_different_set_is_news() {
        let watch = UpdateWatch::default();
        assert_eq!(watch.changed(Vec::new(), Vec::new()), None);
        assert_eq!(watch.changed(vec![offer("1.0.1")], Vec::new()), Some(1));
        assert_eq!(watch.changed(vec![offer("1.0.1")], Vec::new()), None);
        assert_eq!(watch.changed(vec![offer("1.0.2")], Vec::new()), Some(1));
        assert_eq!(watch.changed(Vec::new(), Vec::new()), Some(0));
    }

    #[test]
    fn a_withdrawn_version_is_news_and_counts() {
        let watch = UpdateWatch::default();
        let gone = || WithdrawnVersion {
            plugin: PluginId::parse("notes").unwrap(),
            version: "1.0.0".into(),
            source: SourceId::parse("acme").unwrap(),
        };
        assert_eq!(watch.changed(vec![offer("1.0.1")], vec![gone()]), Some(2));
        assert_eq!(watch.changed(vec![offer("1.0.1")], vec![gone()]), None);
        assert_eq!(watch.changed(vec![offer("1.0.1")], Vec::new()), Some(1));
    }
}
