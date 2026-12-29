//! The broker (wiki: Plugin sandbox › The runner: "It is the broker"): what the runner's host
//! functions need of the grant, shared by all of them and by every instance of the component,
//! and the way each use is reported to the core.

use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock, Weak};
use std::time::Duration;

use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use papote_core::plugin::grant_desk::GrantAskAnswer;
use papote_core::plugin::live_grant::LiveGrant;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::sandbox::{
    Access, GrantedProgram, NetworkEntry, Preopen, ProgramHome, ProxyAccess, StartConfig,
};
use papote_core::plugin::secrets::{SecretRefusal, check_declared, check_reference};
use tokio::sync::{Semaphore, watch};

use crate::core::Core;
use crate::file_report::{FileReport, FileUse, Folding};
use crate::held::Held;
use crate::preopen::{Opened, Pin};
use crate::progress_window::ProgressWindow;
use crate::trash::Undo;

/// Most program runs of one plugin at once (wiki: Plugin sandbox › Limits, 8 per plugin per
/// workspace; a runner serves one plugin in one workspace).
pub const MAX_RUNS: usize = 8;

/// The grant as the host functions use it.
pub struct Broker {
    /// Requests and reports to the core.
    pub core: Arc<Core>,
    /// The workspace, for the reports.
    pub workspace: WorkspaceSlug,
    /// The plugin, for the reports and its secret references.
    pub plugin: PluginId,
    /// The hosts it may reach, the programs it may run (with their recorded paths) and the ids
    /// of its secrets: from the start configuration, replaced by the core's `grant.update`
    /// ([`Broker::set_live`]) when the person allows more while it runs.
    live: RwLock<LiveGrant>,
    /// The runner is serving a `tools/call`: its reports belong to the turn that made it.
    in_tool_call: AtomicBool,
    /// The id of the core's message the runner is serving, which the core maps to its caller
    /// (a `browser.*` request acts for it); `None` between messages and for a timer's tick.
    serving: Mutex<Option<u64>>,
    /// Its pre-opens, to map a folder named in the component to the host.
    pub preopens: Vec<Preopen>,
    /// `${data}`: the default folder of a run, and where its home and temporary folders go.
    pub own_data: PathBuf,
    /// `${cache}`.
    pub own_cache: PathBuf,
    /// The core proxy for its programs.
    pub proxy: Option<ProxyAccess>,
    /// The person's tool folders each program is given (`RUSTUP_HOME`…), set on its runs only.
    pub homes: Vec<ProgramHome>,
    /// The runs under way.
    pub runs: Arc<Semaphore>,
    /// Numbers the runs, for their folders.
    pub run_count: AtomicU64,
    /// Set once the runner is ending: every program's supervisor kills its tree
    /// ([`crate::child::stop_all`]).
    pub stopping: watch::Sender<bool>,
    /// The file uses of the window under way ([`crate::file_report`]).
    files: Mutex<Folding>,
    /// The undo copies of `papote:trash`, in a folder under the app data no pre-open reaches.
    pub(crate) undo: Undo,
    /// The time the calls' clocks were stopped while the core was asked about an access
    /// ([`Broker::ask_grant`]).
    pub held: Held,
    /// The progress the handler call being served reports, which moves its end on.
    pub progress: ProgressWindow,
    /// The identity of each pre-open's folder as opened at start, by its host path
    /// ([`Broker::pin`]): the host-side helpers that reach a pre-open by its path check it.
    pins: OnceLock<Vec<(PathBuf, Pin)>>,
    /// The `401`s of accounts reported to the core ([`Broker::account_rejected`]).
    rejections: accounts::RejectionGate,
    /// The names resolved by an allowed lookup, which a `tcp://` connection needs.
    pub looked_up: crate::sockets::LookedUp,
}

impl Broker {
    /// From the start configuration.
    pub fn new(config: &StartConfig, core: Arc<Core>) -> Arc<Self> {
        Arc::new(Self {
            core,
            workspace: config.workspace.clone(),
            plugin: config.plugin.clone(),
            live: RwLock::new(LiveGrant {
                network: config.network.clone(),
                programs: config.programs.clone(),
                blocked_programs: config.blocked_programs.clone(),
                secrets: config.secrets.clone(),
            }),
            in_tool_call: AtomicBool::new(false),
            serving: Mutex::default(),
            preopens: config.preopens.clone(),
            own_data: config.own_data.clone(),
            own_cache: config.own_cache.clone(),
            proxy: config.proxy.clone(),
            homes: config.homes.clone(),
            runs: Arc::new(Semaphore::new(MAX_RUNS)),
            run_count: AtomicU64::new(0),
            stopping: watch::Sender::new(false),
            files: Mutex::default(),
            undo: Undo::new(
                config
                    .app_data
                    .join("undo")
                    .join(config.workspace.to_string())
                    .join(config.plugin.to_string()),
            ),
            held: Held::default(),
            progress: ProgressWindow::default(),
            pins: OnceLock::new(),
            rejections: accounts::RejectionGate::default(),
            looked_up: crate::sockets::LookedUp::default(),
        })
    }

    /// Records the folders `opened` at start, in the order of the pre-opens, as the only
    /// folders the host-side helpers (trash, a run's folders) may reach by a pre-open's path.
    /// Set once; until then, and for a pre-open not among them or shown by an empty stand-in
    /// (its folder was missing at start), those helpers refuse.
    pub fn pin(&self, opened: &[Opened]) {
        let pins = self
            .preopens
            .iter()
            .filter_map(|p| {
                let o = opened.iter().find(|o| o.guest == p.guest && !o.stand_in)?;
                Some((p.host.clone(), o.pin()))
            })
            .collect();
        if self.pins.set(pins).is_err() {
            eprintln!("runner: the pre-opens were pinned twice; the first stands");
        }
    }

    /// Checks that the pre-open at `host` (its path in the start configuration) still leads to
    /// the folder opened at start: on Unix a folder above a nested pre-open may have been
    /// swapped for a link during the runner's life, and a helper that joins a path to `host`
    /// would then follow it out of the grant. Blocking.
    pub fn check_pinned(&self, host: &Path, guest: &str) -> Result<(), String> {
        let pin = self
            .pins
            .get()
            .and_then(|pins| pins.iter().find(|(h, _)| h == host))
            .map(|(_, pin)| pin);
        match pin {
            Some(pin) if pin.still_at(host) => Ok(()),
            _ => Err(format!(
                "{guest}: the folder granted there is no longer the folder opened when the \
                 plugin started (a link took its place): restart the plugin"
            )),
        }
    }

    pub(crate) fn live(&self) -> std::sync::RwLockReadGuard<'_, LiveGrant> {
        self.live.read().unwrap_or_else(|p| p.into_inner())
    }

    /// The hosts and addresses it may reach now.
    pub fn network(&self) -> Vec<NetworkEntry> {
        self.live().network.clone()
    }

    /// The programs it may run now.
    pub fn programs(&self) -> Vec<GrantedProgram> {
        self.live().programs.clone()
    }

    fn secrets(&self) -> Vec<String> {
        self.live().secrets.clone()
    }

    /// Honours `live` from now on (the core's `grant.update`): a use already checked is not
    /// checked again.
    pub fn set_live(&self, live: LiveGrant) {
        *self.live.write().unwrap_or_else(|p| p.into_inner()) = live;
    }

    /// Replaces only the hosts it may reach.
    #[cfg(test)]
    pub fn set_network(&self, network: Vec<NetworkEntry>) {
        self.live.write().unwrap_or_else(|p| p.into_inner()).network = network;
    }

    /// Replaces only the programs it may run.
    #[cfg(test)]
    pub fn set_programs(&self, programs: Vec<GrantedProgram>) {
        self.live
            .write()
            .unwrap_or_else(|p| p.into_inner())
            .programs = programs;
    }

    /// Marks the reports from now on as made while serving a `tools/call` (or not).
    pub fn set_in_tool_call(&self, on: bool) {
        self.in_tool_call.store(on, Ordering::SeqCst);
    }

    /// Marks the core's message `id` as the one served from now on (`None`: none).
    pub fn set_serving(&self, id: Option<u64>) {
        *self.serving.lock().unwrap_or_else(|p| p.into_inner()) = id;
    }

    /// The id of the core's message being served.
    pub fn serving(&self) -> Option<u64> {
        *self.serving.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn activity(
        &self,
        interface: ActivityInterface,
        target: String,
        outcome: ActivityOutcome,
        bytes: u64,
        reason: Option<String>,
    ) -> Activity {
        let mut activity = Activity::one(
            self.workspace.clone(),
            self.plugin.clone(),
            interface,
            target,
            outcome,
            bytes,
            reason,
        );
        activity.in_tool_call = self.in_tool_call.load(Ordering::SeqCst);
        activity
    }

    /// Reports one use to the core.
    pub fn report(
        &self,
        interface: ActivityInterface,
        target: impl Into<String>,
        outcome: ActivityOutcome,
        bytes: u64,
        reason: Option<String>,
    ) {
        self.core
            .report(&self.activity(interface, target.into(), outcome, bytes, reason));
    }

    /// Reports a refusal a grant would cure (`notGranted`): the core raises the
    /// `permission-refused` card for it.
    pub fn report_not_granted(
        &self,
        interface: ActivityInterface,
        target: impl Into<String>,
        reason: String,
    ) {
        let mut activity = self.activity(
            interface,
            target.into(),
            ActivityOutcome::Refused,
            0,
            Some(reason),
        );
        activity.not_granted = true;
        self.core.report(&activity);
    }

    /// Reports one file use, at once or folded into the window's ([`crate::file_report`]).
    pub fn file_use(&self, used: FileUse) {
        let now = self
            .files
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .record(used);
        if let Some(report) = now {
            self.report_file(report);
        }
    }

    /// Closes the window of file uses: reports what was folded.
    pub fn flush_files(&self) {
        let folded = self.files.lock().unwrap_or_else(|p| p.into_inner()).flush();
        for report in folded {
            self.report_file(report);
        }
    }

    fn report_file(&self, report: FileReport) {
        let mut activity = self.activity(
            ActivityInterface::Filesystem,
            report.target,
            report.outcome,
            0,
            report.reason,
        );
        activity.access = Some(report.access);
        activity.count = report.count;
        activity.not_granted = report.not_granted;
        // A folded summary is sent when the window closes, whatever runs then.
        if report.count > 1 {
            activity.in_tool_call = false;
        }
        self.core.report(&activity);
    }

    /// The plugin's settings, asked of the core, as JSON text. Not reported: settings are the
    /// plugin's own, never a use of a granted resource.
    pub async fn settings(&self) -> Result<String, String> {
        self.core.settings().await.map(|v| v.to_string())
    }

    /// Holds an access the plugin's grant does not list until the core answers whether it goes
    /// on ([`Core::grant_ask`]). On `Granted` the live grant has been replaced already: the
    /// core sends its notification before it answers, on the same channel.
    /// The call's clocks stop while it waits ([`Held`]).
    pub async fn ask_grant(&self, item: &str) -> GrantAskAnswer {
        let _paused = self.held.hold();
        self.core.grant_ask(item, self.serving()).await
    }

    /// The plugin's `confirm.*` request `method` with `params` (JSON object text), for the
    /// conversation whose tool call is served ([`Core::confirm`]): the person's go-ahead, as JSON
    /// text. The call's clocks stop while the person reads ([`Held`]), as for `grant.ask`; the
    /// core pauses its own and logs the ask.
    pub async fn confirm(&self, method: &str, params: &str) -> Result<String, String> {
        let _paused = self.held.hold();
        let answer = self.core.confirm(method, self.serving(), params).await?;
        Ok(answer.to_string())
    }

    /// A `slot.call` with `params` (JSON text), asked of the core, its answer as JSON text. Not
    /// reported: the core decides who may call and checks what comes back.
    pub async fn slot_call(&self, params: &str) -> Result<String, String> {
        self.core.slot_call(params).await.map(|v| v.to_string())
    }

    /// A `slot.list` with `params` (JSON text), asked of the core, its answer as JSON text. Not
    /// reported, as a slot call.
    pub async fn slot_list(&self, params: &str) -> Result<String, String> {
        self.core.slot_list(params).await.map(|v| v.to_string())
    }

    /// A `claude.status` with `params` (JSON text), asked of the core, its answer as JSON text.
    /// Not reported: it reaches no granted resource.
    pub async fn claude_status(&self, params: &str) -> Result<String, String> {
        self.core.claude_status(params).await.map(|v| v.to_string())
    }

    /// A `provider.status` with `params` (JSON text), asked of the core, its answer as JSON
    /// text. Not reported, as `claude.status`: the core answers the plugin's own provider only.
    pub async fn provider_status(&self, params: &str) -> Result<String, String> {
        self.core
            .provider_status(params)
            .await
            .map(|v| v.to_string())
    }

    /// An `anthropic.status` with `params` (JSON text), asked of the core, its answer as JSON
    /// text. Not reported: it reaches no granted resource and holds no key.
    pub async fn anthropic_status(&self, params: &str) -> Result<String, String> {
        self.core
            .anthropic_status(params)
            .await
            .map(|v| v.to_string())
    }

    /// The value of the declared secret `id`, asked of the core; refused, and reported, when
    /// it is not declared. The value is never logged.
    pub async fn secret(&self, id: &str) -> Result<String, String> {
        if let Err(e) = check_declared(id, &self.secrets()) {
            // Not listed: the read waits for the agent's approval level and the person.
            match self
                .ask_grant(&format!("secret:{}/{id}", self.plugin))
                .await
            {
                GrantAskAnswer::Granted if check_declared(id, &self.secrets()).is_ok() => {}
                GrantAskAnswer::Refused { message } => {
                    self.report(
                        ActivityInterface::Secrets,
                        id,
                        ActivityOutcome::Refused,
                        0,
                        Some(message.clone()),
                    );
                    return Err(message);
                }
                _ => return Err(self.secret_refused(id, &e)),
            }
        }
        match self.core.secret(id).await {
            Ok(value) => {
                self.report(
                    ActivityInterface::Secrets,
                    id,
                    ActivityOutcome::Allowed,
                    0,
                    None,
                );
                Ok(value)
            }
            Err(why) => {
                self.report(
                    ActivityInterface::Secrets,
                    id,
                    ActivityOutcome::Failed,
                    0,
                    Some(why.clone()),
                );
                Err(why)
            }
        }
    }

    /// `text` with its secret resolved when it is a reference `secret:<plugin>/<id>`, as is
    /// otherwise. A reference to another plugin's secret or an undeclared one is refused.
    pub async fn resolve(&self, text: &str) -> Result<String, String> {
        match check_reference(text, &self.plugin, &self.secrets()) {
            Ok(None) => Ok(text.to_owned()),
            Ok(Some(id)) => self.secret(&id).await,
            // Its own secret, not declared: the read decides, as for the plugin's own call.
            Err(SecretRefusal::Undeclared(id)) => self.secret(&id).await,
            Err(e) => Err(self.secret_refused(text, &e)),
        }
    }

    fn secret_refused(&self, target: &str, e: &SecretRefusal) -> String {
        let why = e.to_string();
        // Only an own secret not declared is one the person can allow.
        if matches!(e, SecretRefusal::Undeclared(_)) {
            self.report_not_granted(ActivityInterface::Secrets, target, why.clone());
        } else {
            self.report(
                ActivityInterface::Secrets,
                target,
                ActivityOutcome::Refused,
                0,
                Some(why.clone()),
            );
        }
        why
    }

    /// The pre-open `guest`, a path inside the component (`/workspace/src`), lies in, and its
    /// host path, by the text only: a pre-open whose access is at least `access`, the deepest
    /// winning. `..`, `.` and anything but plain names after the pre-open's name are refused.
    pub(crate) fn locate(&self, guest: &str, access: Access) -> Option<(&Preopen, PathBuf)> {
        let guest = guest.replace('\\', "/");
        let mut best: Option<(&Preopen, &str)> = None;
        for p in &self.preopens {
            let Some(rest) = guest.strip_prefix(p.guest.as_str()) else {
                continue;
            };
            if !(rest.is_empty() || rest.starts_with('/')) || p.access < access {
                continue;
            }
            if best.is_none_or(|(b, _)| p.guest.len() > b.guest.len()) {
                best = Some((p, rest));
            }
        }
        let (preopen, rest) = best?;
        let rest = rest.trim_start_matches('/');
        let plain = Path::new(rest)
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
        if !plain {
            return None;
        }
        let path = if rest.is_empty() {
            preopen.host.clone()
        } else {
            preopen.host.join(rest)
        };
        Some((preopen, path))
    }
}

/// Closes the window of file uses every `window` ([`Broker::flush_files`]), until the broker
/// is gone.
pub fn flush_files_every(broker: &Arc<Broker>, window: Duration) {
    let broker: Weak<Broker> = Arc::downgrade(broker);
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(window);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        tick.tick().await; // The first tick is at once.
        loop {
            tick.tick().await;
            let Some(broker) = broker.upgrade() else {
                return;
            };
            broker.flush_files();
        }
    });
}

mod accounts;

#[cfg(test)]
pub(crate) mod tests;
