//! Checking the saved sources (wiki: Updates and distribution › Fetching, states and what the
//! person sees): each enabled TUF source is loaded and verified by
//! [`papote_artifacts::client`], its index kept in `plugin-sources/<id>/index.json`, and what
//! the check found recorded: `lastChecked`, `problem` and `unreachableSince` in
//! `sources.json`, the rest ([`SourceHealth`]) in memory. Every window is then told
//! `plugin.sourcesChanged`.
//!
//! **When:** at the server's start when `checkAtStart` (never delaying the boot), once a day
//! while it runs when `checkDaily`, on `plugin.sourceCheck` (Check now), and after a source is
//! turned on or changes channel. At most [`PARALLEL`] sources are read at once; one source's
//! failure never stops another's, and a source already being read is not read twice.
//!
//! **Not checked:** a source turned off, the Papote catalogue of a build with no address or
//! root (`not-configured`), and a saved local folder (not a TUF repository; step 14).
//!
//! **Nothing over the network while `remoteMarketplace` and `updates` are both off** (Settings ›
//! Experimental; `updates` alone reads the sources for plugin updates): no check over every
//! source runs, the start and daily schedule waits for one of them
//! ([`CheckJob::schedule`]), and a check named for one source runs only when that source is
//! read from a folder (offline-export: `Address::Folder`, the filesystem transport, no
//! network; see [`crate::source_gate`]).

use crate::catalogue_mirrors::{Answered, read_verified};
use crate::hub::Hub;
use crate::source_gate::usable_while_off;
use crate::sources_methods::PluginSources;
use crate::updates_methods::announce_updates;
use papote_artifacts::client::index::SourceIndex;
use papote_artifacts::client::problem::SourceError;
use papote_artifacts::client::transport::HttpsTransport;
use papote_artifacts::client::{SourceClient, SourceRequest, read_index, root_fingerprint};
use papote_artifacts::record::Channel;
use papote_core::background::{BackgroundBegin, BackgroundRegistry, PapotePart};
use papote_core::plugin::sources::{
    CATALOGUE_BADGE, SavedSource, SourceChannel, SourceId, SourceProblem,
};
use papote_core::plugin::sources_check::SourceHealth;
use papote_core::plugin::sources_view::SourceView;
use papote_core::time::{Clock, Timestamp};
use papote_plugin_host::sources::SourcesStore;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Semaphore;

/// The most sources read at once.
pub const PARALLEL: usize = 4;
/// How often a running server checks again, when `checkDaily`.
pub const DAILY: Duration = Duration::from_secs(24 * 60 * 60);
/// The trusted root of a source other than the catalogue, in its state folder.
pub const ROOT_FILE: &str = papote_plugin_host::sources::ROOT_FILE;

/// The reader of the sources and what the last checks found. One per server.
#[derive(Debug)]
pub struct SourceChecks {
    /// Why the https client could not be made, if it could not: every check then says so.
    client: Result<SourceClient, String>,
    health: Mutex<HashMap<SourceId, SourceHealth>>,
    running: Mutex<HashSet<SourceId>>,
    limit: Semaphore,
    /// The fingerprint of the root this build trusts for the Papote catalogue.
    papote_root: Option<String>,
    /// The address each source last answered from, where its logos are fetched.
    pub(crate) answered: Answered,
}

impl SourceChecks {
    /// Reads https sources with Papote's own transport (https only); `catalogue_root` is the
    /// root this build trusts for the Papote catalogue, whose fingerprint grants its badge.
    pub fn new(catalogue_root: Option<&[u8]>) -> Self {
        let agent = format!("Papote/{}", crate::PAPOTE_VERSION);
        let papote_root = catalogue_root.and_then(|r| root_fingerprint(r).ok());
        let mut health = HashMap::new();
        if let Some(fingerprint) = &papote_root {
            let known = SourceHealth {
                root_fingerprint: Some(fingerprint.clone()),
                ..SourceHealth::default()
            };
            health.insert(SourceId::catalogue(), known);
        }
        Self {
            client: HttpsTransport::new(&agent)
                .map(SourceClient::new)
                .map_err(|e| e.to_string()),
            health: Mutex::new(health),
            running: Mutex::default(),
            limit: Semaphore::new(PARALLEL),
            papote_root,
            answered: Answered::default(),
        }
    }

    /// The row with what the last check of its source found laid over it, and the Papote
    /// badge when its root is the Papote catalogue's (the badge follows the root; no saved
    /// source can name itself "Papote").
    pub fn with_health(&self, view: SourceView) -> SourceView {
        let health = lock(&self.health).get(&view.id).cloned();
        let mut view = match health {
            Some(h) => view.with_health(&h),
            None => view,
        };
        if let Some(badge) = view
            .root_fingerprint
            .as_deref()
            .and_then(|f| self.root_badge(f))
        {
            view.badge = Some(badge);
        }
        view
    }

    /// The badge a root grants by its fingerprint, whatever its source is named: "Papote"
    /// when it is the Papote catalogue's root, else none.
    pub fn root_badge(&self, fingerprint: &str) -> Option<String> {
        let papote = self.papote_root.as_deref()?;
        same_fingerprint(papote, fingerprint).then(|| CATALOGUE_BADGE.to_owned())
    }

    /// Fills what is known before any check: the last index of each of `ids` (its count, the
    /// fingerprint it verified against and the date its copy was made).
    pub async fn preload(&self, store: &SourcesStore, ids: &[SourceId]) {
        for id in ids {
            if let Some(index) = read_index(&store.state_dir(id)).await {
                let health = from_index(&index);
                self.set(id, health);
            }
        }
    }

    /// The reader of the sources, or why this machine cannot make https requests.
    pub(crate) fn client(&self) -> Result<&SourceClient, SourceError> {
        self.client.as_ref().map_err(|e| {
            SourceError::Unreachable(format!("this computer cannot make https requests: {e}"))
        })
    }

    fn set(&self, id: &SourceId, health: SourceHealth) {
        lock(&self.health).insert(id.clone(), health);
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // A panic while holding it leaves a map, never half an entry.
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// What a source needs to be checked: the sources, the windows, the installed plugins.
#[derive(Clone)]
pub(crate) struct CheckJob {
    pub sources: PluginSources,
    pub hub: Arc<Hub>,
    /// The installed plugins, whose update offers are worked out again after each check.
    pub installed: Option<crate::installed_methods::InstalledPlugins>,
    /// The server's clock, which dates each check (`lastChecked`).
    pub clock: Arc<dyn Clock>,
    /// Where each check shows while it reads its source.
    pub background: Arc<BackgroundRegistry>,
}

impl CheckJob {
    /// Checks every enabled source, or only `only`, each in its own task; returns once all
    /// ended.
    pub async fn run(self, only: Option<SourceId>) {
        let remote_on = self.sources.experimental.now().reads_sources();
        // Neither the marketplace nor plugin updates on: no check over every source, only the
        // one named, and only if it reads a folder.
        if !remote_on && only.is_none() {
            return;
        }
        let store = self.sources.store.clone();
        let Ok(read) = tokio::task::spawn_blocking(move || store.read()).await else {
            return;
        };
        let mut tasks = tokio::task::JoinSet::new();
        for source in read.file.sources {
            let gated = !remote_on && !usable_while_off(source.kind);
            let skipped = only.as_ref().is_some_and(|id| id != &source.id);
            if gated || skipped || !self.checkable(&source) {
                continue;
            }
            tasks.spawn(self.clone().check(source));
        }
        while tasks.join_next().await.is_some() {}
    }

    /// Starts the start check (when the settings say so) and the daily one, in the background,
    /// while the sources are read ([`ExperimentalFlags::reads_sources`]: `remoteMarketplace`
    /// or `updates` on): both turned off, the schedule stops; one turned on again, it starts
    /// as at the server's start.
    ///
    /// [`ExperimentalFlags::reads_sources`]: papote_core::experimental::ExperimentalFlags::reads_sources
    pub fn schedule(self) {
        let mut flags = self.sources.experimental.watch();
        tokio::spawn(async move {
            loop {
                if !until_sources_read(&mut flags, true).await {
                    return;
                }
                if self.settings().await.is_some_and(|s| s.check_at_start) {
                    self.clone().run(None).await;
                }
                // D21: whatever the start check found is now all there is; the windows may
                // fold it into one digest.
                self.sources.updates.settle();
                self.announce_updates().await;
                loop {
                    tokio::select! {
                        () = tokio::time::sleep(DAILY) => {
                            if self.settings().await.is_some_and(|s| s.check_daily) {
                                self.clone().run(None).await;
                            }
                        }
                        live = until_sources_read(&mut flags, false) => {
                            if !live {
                                return;
                            }
                            break;
                        }
                    }
                }
            }
        });
    }

    /// The plugin update settings saved now; `None` when they cannot be read.
    pub(crate) async fn settings(
        &self,
    ) -> Option<papote_core::plugin::sources::PluginUpdateSettings> {
        let store = self.sources.store.clone();
        tokio::task::spawn_blocking(move || store.read().file.updates)
            .await
            .ok()
    }

    fn checkable(&self, source: &SavedSource) -> bool {
        source.enabled
            && source.kind.is_tuf()
            && !(source.is_catalogue() && self.sources.catalogue.not_configured().is_some())
    }

    /// Reads one source, records what it found and tells every window.
    async fn check(self, source: SavedSource) {
        let Some(running) = Running::take(&self.sources.checks.running, &source.id) else {
            return;
        };
        // The semaphore is never closed, so this always holds a permit until the read ends.
        let permit = self.sources.checks.limit.acquire().await;
        let shown = BackgroundBegin::papote(PapotePart::Server, "Checking a plugin source")
            .with_detail(source.name.clone());
        let shown = self.background.scope(shown);
        let outcome = self.read(&source).await;
        drop((permit, shown));
        let now = self.clock.now();
        let problem = outcome.as_ref().err().map(problem_of);
        let previous = lock(&self.sources.checks.health).get(&source.id).cloned();
        let health = match &outcome {
            Ok(index) => from_index(index),
            Err(e) => failed(e, previous.as_ref()),
        };
        if let Err(e) = &outcome {
            eprintln!("papote-server: plugin source {}: {e}", source.id);
        }
        self.sources.checks.set(&source.id, health);
        let store = self.sources.store.clone();
        let id = source.id.clone();
        let recorded = tokio::task::spawn_blocking(move || {
            store.change(|f| {
                f.record_check(&id, now, problem);
                Ok(())
            })
        })
        .await;
        if let Ok(Err(e)) = recorded {
            eprintln!("papote-server: plugin source {}: {e}", source.id);
        }
        drop(running);
        self.hub.plugin_sources_changed();
        self.announce_updates().await;
    }

    /// Works the update offers out again from the indexes as they are now.
    async fn announce_updates(&self) {
        announce_updates(&self.sources, self.installed.as_ref(), &self.hub).await;
    }

    async fn read(&self, source: &SavedSource) -> Result<SourceIndex, SourceError> {
        let client = self.sources.checks.client()?;
        let state_dir = self.sources.store.state_dir(&source.id);
        let root = match source.is_catalogue() {
            true => self.sources.catalogue.root.clone().unwrap_or_default(),
            false => trusted_root(source, &state_dir).await?,
        };
        let (root, state_dir) = (&root, &state_dir);
        read_verified(&self.sources, source, |address| async move {
            client
                .refresh(SourceRequest {
                    address: &address,
                    root,
                    state_dir,
                    channel: channel_of(source.channel),
                })
                .await
        })
        .await
    }
}

/// A source being checked, held in `running` while its check lasts. Dropped, whether the
/// check ended, panicked or was cancelled, it lets the source go: a check that went wrong never
/// leaves its source unchecked until the server restarts.
struct Running<'a> {
    set: &'a Mutex<HashSet<SourceId>>,
    id: SourceId,
}

impl<'a> Running<'a> {
    /// Marks `id` as being checked; `None` when a check of it is under way already.
    fn take(set: &'a Mutex<HashSet<SourceId>>, id: &SourceId) -> Option<Self> {
        lock(set).insert(id.clone()).then(|| Self {
            set,
            id: id.clone(),
        })
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        lock(self.set).remove(&self.id);
    }
}

/// Waits until the sources are read (`remoteMarketplace` or `updates` on) or not, as `on`
/// says (at once when they already are); `false` when the flags are gone (the server is
/// stopping).
async fn until_sources_read(
    flags: &mut tokio::sync::watch::Receiver<papote_core::experimental::ExperimentalFlags>,
    on: bool,
) -> bool {
    flags.wait_for(|f| f.reads_sources() == on).await.is_ok()
}

/// The root the person confirmed for `source`, refused when missing or not the one whose
/// fingerprint they saw.
pub(crate) async fn trusted_root(
    source: &SavedSource,
    state_dir: &std::path::Path,
) -> Result<Vec<u8>, SourceError> {
    let path = state_dir.join(ROOT_FILE);
    let root = tokio::fs::read(&path).await.map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            SourceError::Untrusted("the root trusted for it is missing: add it again".into())
        }
        _ => SourceError::Unreachable(format!(
            "this computer's copy of it: {}: {e}",
            path.display()
        )),
    })?;
    let found = root_fingerprint(&root).map_err(SourceError::Untrusted)?;
    match source.root_fingerprint.as_deref() {
        Some(confirmed) if same_fingerprint(confirmed, &found) => Ok(root),
        _ => Err(SourceError::Untrusted(
            "the root kept for it is not the one confirmed when it was added".into(),
        )),
    }
}

/// Fingerprints compared on their hex digits, ignoring spaces and case.
pub(crate) fn same_fingerprint(a: &str, b: &str) -> bool {
    let digits = |s: &str| -> String {
        s.chars()
            .filter(|c| !c.is_whitespace())
            .flat_map(char::to_lowercase)
            .collect()
    };
    digits(a) == digits(b)
}

pub(crate) fn channel_of(channel: SourceChannel) -> Channel {
    match channel {
        SourceChannel::Stable => Channel::Stable,
        SourceChannel::Beta => Channel::Beta,
    }
}

fn source_channel(channel: Channel) -> SourceChannel {
    match channel {
        Channel::Stable => SourceChannel::Stable,
        Channel::Beta => SourceChannel::Beta,
    }
}

pub(crate) fn problem_of(e: &SourceError) -> SourceProblem {
    match e {
        SourceError::Unreachable(_) => SourceProblem::Unreachable,
        SourceError::Expired { .. } => SourceProblem::Expired,
        SourceError::Untrusted(_) => SourceProblem::Untrusted,
    }
}

/// What a verified index says; the fingerprint is the root's as loaded.
fn from_index(index: &SourceIndex) -> SourceHealth {
    SourceHealth {
        plugin_count: Some(u32::try_from(index.plugin_count()).unwrap_or(u32::MAX)),
        root_fingerprint: Some(index.root_fingerprint.clone()),
        message: None,
        expired_on: None,
        made_on: index.made_on.as_deref().and_then(millis),
        channel: Some(source_channel(index.channel)),
    }
}

/// What a failure leaves: the reason, and the fingerprint known before.
fn failed(e: &SourceError, previous: Option<&SourceHealth>) -> SourceHealth {
    let expired_on = match e {
        SourceError::Expired { on, .. } => on.map(|t| Timestamp(t.as_millisecond())),
        _ => None,
    };
    SourceHealth {
        root_fingerprint: previous.and_then(|p| p.root_fingerprint.clone()),
        message: Some(e.to_string()),
        expired_on,
        ..SourceHealth::default()
    }
}

/// An RFC 3339 time as milliseconds.
fn millis(text: &str) -> Option<Timestamp> {
    text.parse::<jiff::Timestamp>()
        .ok()
        .map(|t| Timestamp(t.as_millisecond()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_that_panics_lets_its_source_be_checked_again() {
        let running = Mutex::new(HashSet::new());
        let id = SourceId::catalogue();
        let held = Running::take(&running, &id);
        assert!(held.is_some());
        assert!(Running::take(&running, &id).is_none(), "taken twice");
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _held = held;
            panic!("the index parse failed");
        }));
        assert!(panicked.is_err());
        assert!(Running::take(&running, &id).is_some(), "still running");
    }

    #[test]
    fn fingerprints_compare_on_their_digits() {
        assert!(same_fingerprint("4F9A 33c1", "4f9a33c1"));
        assert!(!same_fingerprint("4f9a 33c1", "4f9a 33c2"));
    }

    #[test]
    fn a_failure_keeps_the_fingerprint_and_says_why() {
        let before = SourceHealth {
            plugin_count: Some(3),
            root_fingerprint: Some("aaaa".into()),
            ..SourceHealth::default()
        };
        let e = SourceError::Expired {
            message: "timestamp metadata is expired".into(),
            on: Some(jiff::Timestamp::from_millisecond(5).unwrap()),
        };
        let h = failed(&e, Some(&before));
        assert_eq!(h.root_fingerprint.as_deref(), Some("aaaa"));
        assert_eq!(h.plugin_count, None);
        assert_eq!(h.expired_on, Some(Timestamp(5)));
        assert_eq!(h.message.as_deref(), Some("timestamp metadata is expired"));
        assert_eq!(problem_of(&e), SourceProblem::Expired);
    }
}
