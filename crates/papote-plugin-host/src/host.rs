//! The host's state: one slot per (workspace, plugin), each with at most one process, started
//! on demand and marked failed when it cannot start or exits on its own. The rest runs on.

use crate::catalog::{Catalog, Entry};
use crate::client::Client;
use crate::compile::Compiles;
use crate::requests::{Declared, LockedReads};
use crate::sandbox::Sandbox;
use papote_core::automation::{NoAutomations, PluginAutomations};
use papote_core::ids::WorkspaceSlug;
use papote_core::not_found::NotFoundReason;
use papote_core::plugin::PluginError;
use papote_core::plugin::accounts::{NoAccounts, PluginAccountSource};
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::confirm_ask::ConfirmDesk;
use papote_core::plugin::conversation_tags::{NoConversations, PluginConversations};
use papote_core::plugin::grant_desk::GrantDesk;
use papote_core::plugin::live_grant::Allowances;
use papote_core::plugin::manifest::Manifest;
use papote_core::plugin::settings::{LocalSetting, SettingApproval};
use papote_core::plugin::view::{PluginState, StatusValue, paths};
use papote_core::provider::ToolSpec;
use papote_core::view::{EventSink, PatchOp, Topic};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, RwLock, RwLockReadGuard, Weak};
use std::time::Duration;

/// How long the host waits on a plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeouts {
    /// `initialize` and `tools/list`, from the spawn.
    pub start: Duration,
    /// One `tools/call`.
    pub tool: Duration,
    /// One handler call (status, view calls). For a view's call, the longest silence: each
    /// progress report it sends starts it again ([`crate::client_progress`]).
    pub handler: Duration,
    /// The longest a view's handler call may run however much progress it reports
    /// ([`papote_core::plugin::handler_progress::HANDLER_PROGRESS_CAP`], 10 minutes).
    pub handler_progress_cap: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            start: Duration::from_secs(20),
            tool: Duration::from_secs(120),
            handler: Duration::from_secs(15),
            handler_progress_cap: papote_core::plugin::handler_progress::HANDLER_PROGRESS_CAP,
        }
    }
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

pub(crate) fn read<T>(m: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    m.read().unwrap_or_else(|p| p.into_inner())
}

/// A plugin in one workspace.
pub(crate) struct Slot {
    pub ws: WorkspaceSlug,
    pub dir: PathBuf,
    pub manifest: Manifest,
    /// Read from a local folder, not installed: a backend file changed since its grant
    /// recorded it is logged, not refused ([`crate::start_pin::check_pin`]).
    pub local: bool,
    /// Held while starting, so concurrent callers wait for one start.
    pub start: tokio::sync::Mutex<()>,
    pub state: Mutex<SlotState>,
    /// The secrets its runner's `secret.read` is answered for: the grant's, and what is lent
    /// ([`crate::lent`]); replaced at each start and grant update.
    pub declared: Declared,
    /// Its runner's secret reads answered "locked" so far ([`LockedReads`]).
    pub locked_reads: LockedReads,
}

pub(crate) struct SlotState {
    pub phase: PluginState,
    pub error: Option<String>,
    pub client: Option<Arc<Client>>,
    /// The tools its last `tools/list` gave, kept across restarts within the server's life
    /// (replaced at the next start); `None` until a start read one.
    pub tools: Option<Vec<ToolSpec>>,
    pub values: Vec<Option<StatusValue>>,
    /// Raised at each start, so the exit of an older process is ignored; raised too when the
    /// plugin is removed, so a start under way then is stopped when it ends.
    pub generation: u64,
    /// The plugin was removed from the workspace: nothing more is published for this slot.
    pub removed: bool,
    /// What keeps it from its idle stop, and since when it is idle ([`crate::lifecycle`]).
    pub busy: crate::lifecycle::Busy,
    /// The dev copy its process runs from, while that process lives ([`crate::devcopy`]).
    pub copy: Option<Weak<crate::devcopy::DevCopy>>,
    /// How often it may send a `notice` ([`papote_core::plugin::plugin_notice`]).
    pub notices: papote_core::plugin::plugin_notice::NoticeGate,
    /// When it sent its `notify`s of the last minute, well-formed or not, so at most five a
    /// minute reach the core and Activity ([`crate::notify_person`]).
    pub notifies: Vec<std::time::Instant>,
    /// How often it may push `view.event`, `status.changed` and `linksChanged`
    /// ([`crate::push_rate`]).
    pub pushes: crate::push_rate::PushRates,
}

pub(crate) struct Inner {
    /// The plugins found; an entry is replaced by a **Reload** ([`crate::reload`]). Read
    /// through [`Inner::catalog`] and [`Inner::entry`].
    pub catalog: RwLock<Catalog>,
    pub sink: Arc<dyn EventSink>,
    /// The plugins added to each workspace, in the order added. Locked before `slots` when
    /// both are held, so a plugin removed can never get a new slot.
    pub added: Mutex<HashMap<WorkspaceSlug, Vec<PluginGrant>>>,
    pub slots: Mutex<HashMap<(WorkspaceSlug, String), Arc<Slot>>>,
    pub timeouts: Timeouts,
    pub version: String,
    /// How wasm plugins are started; `None` when the host was given no runner.
    pub sandbox: Option<Sandbox>,
    /// Each workspace's folder, `${workspace}` of its wasm plugins; none when absent.
    pub folders: Mutex<HashMap<WorkspaceSlug, PathBuf>>,
    /// The wasm components compiled or being compiled, one per plugin.
    pub compiles: Compiles,
    /// The `workspaceHas` facts known of each workspace folder ([`crate::workspace_facts`]).
    pub facts: crate::workspace_facts::Facts,
    /// What **Allow once** lends each plugin in each workspace ([`crate::lent`]).
    pub lent: Mutex<HashMap<(WorkspaceSlug, String), Allowances>>,
    /// Each plugin's settings in each workspace, as last read ([`crate::settings`]).
    pub settings: Mutex<HashMap<(WorkspaceSlug, String), crate::settings::Cached>>,
    /// The person's approvals of `sensitive` values, per workspace.
    pub approvals: Mutex<HashMap<WorkspaceSlug, Vec<SettingApproval>>>,
    /// The settings kept on this computer (absolute folders), per workspace, as the store
    /// holds them; a removed plugin's entries are forgotten with it.
    pub local_settings: Mutex<HashMap<WorkspaceSlug, Vec<LocalSetting>>>,
    /// Held while a settings file is written, so two saves never interleave.
    pub writing: Mutex<()>,
    /// Held while settings are read again and compared, so a change is told once.
    pub rereading: Mutex<()>,
    /// Itself, for what a process's requests read ([`crate::requests`]).
    pub me: Weak<Inner>,
    /// How long each workspace's plugins may stay idle ([`crate::lifecycle`]).
    pub idle: crate::lifecycle::IdleStops,
    /// Set once the server stops ([`crate::shutdown`]): no process starts after it.
    pub closing: std::sync::atomic::AtomicBool,
    /// Where a not-listed access of a plugin waits for the agent's approval level
    /// ([`Host::set_grant_desk`]); a desk nobody pumps until the engine shares its own.
    pub grants: RwLock<Arc<GrantDesk>>,
    /// Where its processes are registered and `processes.owners` is read
    /// ([`Host::set_process_owners`]); a detached registry until the server binds its own.
    pub owners: crate::process_owners::Owners,
    /// Where `conversation.*` and the workspace's name are asked ([`Host::set_conversations`]);
    /// none until the server binds the engine.
    pub conversations: RwLock<Arc<dyn PluginConversations>>,
    /// Where a plugin's own `confirm.ask` waits for the person ([`Host::set_confirm_desk`]);
    /// a desk nobody pumps (every ask refused) until the engine shares its own.
    pub confirms: RwLock<Arc<ConfirmDesk>>,
    /// Where a runner's `automation.*` is answered ([`Host::set_automations`]); none until the
    /// server binds the core's automations.
    pub automations: RwLock<Arc<dyn PluginAutomations>>,
    /// Where the `account.*` requests read the person's accounts and their tokens
    /// ([`Host::set_accounts`]); none until the server binds its service.
    pub accounts: RwLock<Arc<dyn PluginAccountSource>>,
    /// Where background activities are shown ([`Host::set_background`]); a registry that
    /// records nothing until the server binds its own.
    pub background: RwLock<Arc<papote_core::background::BackgroundRegistry>>,
    /// How many events each plugin reported over the last minute ([`crate::requests_event`]).
    pub event_limiter: Arc<papote_core::plugin::activity_event::EventLimiter>,
    /// The processes of plugins removed from each workspace, until their tree is gone: what the
    /// removal of the workspace's plugin files waits for ([`crate::workspace_files`]).
    pub stopping: crate::workspace_files::Stopping,
}

/// The plugin host. Cheap to clone. Implements the core's
/// [`papote_core::plugin::PluginHost`], the core's port for every plugin call.
#[derive(Clone)]
pub struct Host {
    pub(crate) inner: Arc<Inner>,
}

impl Host {
    /// A host over `catalog`, publishing on `workspace/<slug>/plugins` through `sink`.
    /// `version` is Papote's, sent in `initialize`.
    pub fn new(catalog: Catalog, sink: Arc<dyn EventSink>, version: &str) -> Self {
        Self::with_timeouts(catalog, sink, version, Timeouts::default())
    }

    /// As [`Host::new`], with other timeouts.
    pub fn with_timeouts(
        catalog: Catalog,
        sink: Arc<dyn EventSink>,
        version: &str,
        timeouts: Timeouts,
    ) -> Self {
        Self::with_sandbox(catalog, sink, version, timeouts, None)
    }

    /// As [`Host::with_timeouts`], starting `backend.kind: "wasm"` plugins through
    /// `sandbox`'s runner. Without one, a wasm plugin fails to start and says why.
    pub fn with_sandbox(
        catalog: Catalog,
        sink: Arc<dyn EventSink>,
        version: &str,
        timeouts: Timeouts,
        sandbox: Option<Sandbox>,
    ) -> Self {
        let inner = Arc::new_cyclic(|me| Inner {
            catalog: RwLock::new(catalog),
            sink,
            added: Mutex::default(),
            slots: Mutex::default(),
            timeouts,
            version: version.to_owned(),
            sandbox,
            folders: Mutex::default(),
            compiles: Compiles::default(),
            facts: Default::default(),
            lent: Mutex::default(),
            settings: Mutex::default(),
            approvals: Mutex::default(),
            local_settings: Mutex::default(),
            writing: Mutex::default(),
            rereading: Mutex::default(),
            me: me.clone(),
            idle: Default::default(),
            closing: Default::default(),
            grants: RwLock::default(),
            owners: RwLock::default(),
            conversations: RwLock::new(Arc::new(NoConversations)),
            confirms: RwLock::default(),
            automations: RwLock::new(Arc::new(NoAutomations)),
            accounts: RwLock::new(Arc::new(NoAccounts)),
            background: RwLock::new(papote_core::background::BackgroundRegistry::detached()),
            event_limiter: Arc::default(),
            stopping: Default::default(),
        });
        crate::settings_watch::start(Arc::downgrade(&inner));
        if let Some(root) = inner.dev_root() {
            // Leftover copies of a server that crashed; nobody waits for it.
            std::thread::spawn(move || crate::devcopy::sweep(&root));
        }
        Self { inner }
    }

    /// The plugins found, as they stand now (a **Reload** replaces one).
    pub fn catalog(&self) -> Catalog {
        self.inner.catalog()
    }

    /// Shares `desk` with the engine: what a plugin's code reaches beyond its permissions is
    /// asked of the agent's approval level there ([`GrantDesk`]). Without it nothing is asked
    /// and such an access is refused as before.
    pub fn set_grant_desk(&self, desk: Arc<GrantDesk>) {
        *self.inner.grants.write().unwrap_or_else(|p| p.into_inner()) = desk;
    }

    /// Shares `desk` with the engine: a plugin's own `confirm.ask` during a conversation's tool
    /// call raises a card in that conversation ([`ConfirmDesk`]). Without it every ask is
    /// refused.
    pub fn set_confirm_desk(&self, desk: Arc<ConfirmDesk>) {
        *self
            .inner
            .confirms
            .write()
            .unwrap_or_else(|p| p.into_inner()) = desk;
    }

    /// Binds what answers a plugin's `conversation.*` requests and names its workspace in
    /// `_meta["papote/workspace"]`: the engine, in the server. Until then the requests are
    /// refused and the name is the slug.
    pub fn set_conversations(&self, conversations: Arc<dyn PluginConversations>) {
        *self
            .inner
            .conversations
            .write()
            .unwrap_or_else(|p| p.into_inner()) = conversations;
    }

    /// Binds what answers a runner's `automation.*` requests, once the host has checked the
    /// plugin's `automation` grant: the core's automations, in the server. Until then they
    /// are refused.
    pub fn set_automations(&self, automations: Arc<dyn PluginAutomations>) {
        *self
            .inner
            .automations
            .write()
            .unwrap_or_else(|p| p.into_inner()) = automations;
    }

    /// Binds where a plugin's `account.*` requests read the person's connected accounts and
    /// their tokens, once the host has checked the plugin's grant: the core's account service,
    /// in the server. Until then no account is connected.
    pub fn set_accounts(&self, accounts: Arc<dyn PluginAccountSource>) {
        *self
            .inner
            .accounts
            .write()
            .unwrap_or_else(|p| p.into_inner()) = accounts;
    }

    /// The slots in `ws` of the plugins found there that have a backend.
    pub(crate) fn backends(&self, ws: &WorkspaceSlug) -> Vec<Arc<Slot>> {
        self.inner
            .catalog()
            .entries
            .iter()
            .filter_map(|e| e.manifest.as_ref().ok())
            .filter(|m| m.backend.is_some())
            .filter_map(|m| self.inner.slot(ws, m.id.as_str()).ok())
            .collect()
    }
}

impl Inner {
    /// The desk where a plugin's not-listed access waits for the agent's approval level.
    pub(crate) fn grant_desk(&self) -> Arc<GrantDesk> {
        read(&self.grants).clone()
    }

    /// The desk where a plugin's own `confirm.ask` waits for the person.
    pub(crate) fn confirm_desk(&self) -> Arc<ConfirmDesk> {
        read(&self.confirms).clone()
    }

    /// What answers `conversation.*` now ([`Host::set_conversations`]).
    pub(crate) fn conversations(&self) -> Arc<dyn PluginConversations> {
        read(&self.conversations).clone()
    }

    /// What answers `automation.*` now ([`Host::set_automations`]).
    pub(crate) fn automations(&self) -> Arc<dyn PluginAutomations> {
        read(&self.automations).clone()
    }

    /// The name of workspace `ws` as the core knows it, else its slug.
    pub(crate) async fn workspace_name(&self, ws: &WorkspaceSlug) -> String {
        self.conversations()
            .workspace_name(ws)
            .await
            .unwrap_or_else(|| ws.to_string())
    }

    /// The plugins found, as they stand now: a copy of the list (the entries are shared), so
    /// no lock is held while it is read.
    pub fn catalog(&self) -> Catalog {
        read(&self.catalog).clone()
    }

    /// The entry keyed `key` ([`Entry::key`]) as it stands now.
    pub fn entry(&self, key: &str) -> Option<Arc<Entry>> {
        read(&self.catalog).get(key).cloned()
    }

    /// The slot of `key` in `ws`, made on first use. A refused manifest is unavailable; a
    /// plugin not added to `ws` is not found there.
    pub fn slot(&self, ws: &WorkspaceSlug, key: &str) -> Result<Arc<Slot>, PluginError> {
        let entry = self.entry(key).ok_or_else(|| {
            PluginError::not_found(NotFoundReason::UnknownPlugin, format!("plugin {key}"))
        })?;
        let manifest = entry
            .manifest
            .as_ref()
            .map_err(|e| PluginError::Unavailable(e.clone()))?;
        let added = lock(&self.added);
        let Some(grant) = self.stored_grant_in(&added, ws, key) else {
            return Err(PluginError::not_found(
                NotFoundReason::NotAdded,
                format!("plugin {key} is not added to workspace {ws}"),
            ));
        };
        if let Some(why) = self.held_back(grant) {
            return Err(PluginError::Unavailable(format!(
                "{key} is held back in this workspace: {why}"
            )));
        }
        let mut slots = lock(&self.slots);
        let slot = slots
            .entry((ws.clone(), key.to_owned()))
            .or_insert_with(|| Arc::new(new_slot(ws, &entry, manifest)));
        Ok(slot.clone())
    }

    /// The slot if it was made already (nothing starts).
    pub fn existing(&self, ws: &WorkspaceSlug, key: &str) -> Option<Arc<Slot>> {
        lock(&self.slots)
            .get(&(ws.clone(), key.to_owned()))
            .cloned()
    }

    /// Publishes `ops` about `slot`, unless it was removed from its workspace.
    pub fn publish(&self, slot: &Slot, ops: Vec<PatchOp>) {
        if lock(&slot.state).removed {
            return;
        }
        self.sink.publish(&Topic::Plugins(slot.ws.clone()), ops);
    }

    /// Sets the slot's phase and error and publishes them. A plugin that fails, or leaves the
    /// failed state, changes what `slot.list` answers: the owners of the view slots it fills
    /// are told ([`Inner::tell_slot_owners`]).
    pub(crate) fn set_phase(&self, slot: &Slot, phase: PluginState, error: Option<String>) {
        let (was_failed, removed) = {
            let mut st = lock(&slot.state);
            let was_failed = st.phase == PluginState::Failed;
            st.phase = phase;
            st.error = error.clone();
            (was_failed, st.removed)
        };
        self.publish(
            slot,
            vec![
                PatchOp::set(paths::state(&slot.manifest.id), &phase),
                PatchOp::set(paths::error(&slot.manifest.id), &error),
            ],
        );
        if !removed && was_failed != (phase == PluginState::Failed) {
            self.tell_slot_owners(&slot.ws, &[slot.manifest.id.as_str()]);
        }
    }
}

fn new_slot(ws: &WorkspaceSlug, entry: &Entry, manifest: &Manifest) -> Slot {
    let phase = if manifest.backend.is_some() {
        PluginState::Idle
    } else {
        PluginState::NoBackend
    };
    Slot {
        ws: ws.clone(),
        dir: entry.dir.clone(),
        manifest: manifest.clone(),
        local: matches!(
            entry.origin,
            papote_core::plugin::install::PluginOrigin::Local { .. }
        ),
        start: tokio::sync::Mutex::new(()),
        state: Mutex::new(SlotState {
            phase,
            error: None,
            client: None,
            tools: None,
            values: vec![None; manifest.contribute.status.len()],
            generation: 0,
            removed: false,
            busy: crate::lifecycle::Busy::default(),
            copy: None,
            notices: Default::default(),
            notifies: Vec::new(),
            pushes: Default::default(),
        }),
        declared: Declared::default(),
        locked_reads: LockedReads::default(),
    }
}

pub(crate) fn running(slot: &Slot) -> Option<Arc<Client>> {
    lock(&slot.state).client.clone()
}

/// `{ "workspace": <slug>, "id": <item> }`: the params of a status handler.
pub(crate) fn status_params(slot: &Slot, id: &str) -> Value {
    json!({ "workspace": slot.ws.as_str(), "id": id })
}
