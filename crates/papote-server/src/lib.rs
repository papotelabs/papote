//! The Papote sidecar: one WebSocket on 127.0.0.1 speaking JSON-RPC 2.0, wiring the SQLite
//! store and a provider to the core. The binary (`main.rs`) only reads its arguments and token.

pub mod activity_rpc;
pub mod activity_writer;
pub mod agent_files;
pub mod attachment_methods;
pub mod auth;
pub mod auto_updates;
pub mod boot_out;
pub mod builtin_source;
pub mod catalogue;
pub(crate) mod catalogue_mirrors;
pub mod claude_status;
pub mod command_methods;
pub mod commands;
pub mod config;
mod connection;
pub mod conversation_rename;
mod core_methods;
pub mod data_lock;
pub mod demo;
pub mod error_data;
pub mod experimental;
pub mod experimental_methods;
mod folder_trash;
mod fs_methods;
mod fs_read;
pub mod fs_rpc;
pub mod fs_watch;
pub mod general;
pub mod general_methods;
mod git_clone;
pub mod hub;
mod install_methods;
pub mod install_pending;
pub mod install_rpc;
pub mod installed_methods;
mod keys_methods;
pub mod learn_methods;
pub mod local_sources;
pub mod methods;
pub mod notifications;
pub mod os_signals;
pub mod outbox;
pub mod output_retention;
pub mod plugin_life_rpc;
pub mod plugin_loading;
mod plugin_methods;
mod plugin_offers;
mod plugin_reload_methods;
pub mod plugin_reveal;
pub mod plugin_rpc;
mod prepared_methods;
pub mod provider_admin;
pub mod provider_detect;
pub mod provider_factory;
pub mod provider_methods;
mod pty_input;
pub mod pty_methods;
pub mod pty_rpc;
mod pty_sender;
mod remote_methods;
mod remote_read;
pub mod remote_rpc;
pub mod rpc;
pub mod rtk;
pub mod screencast_methods;
pub mod screencast_rpc;
pub mod secret_methods;
pub mod settings_methods;
pub mod shutdown;
mod source_add_methods;
pub mod source_add_rpc;
pub mod source_checks;
pub(crate) mod source_gate;
mod source_install_methods;
pub mod source_install_rpc;
pub mod sources_methods;
pub mod sources_rpc;
mod stream_lanes;
pub mod system;
pub mod updates_methods;
pub mod window_console_methods;
pub mod workspace_folder;
pub mod workspace_folders;
pub mod workspace_methods;

use activity_writer::ActivityWriter;
use auth::{Gate, Token};
use hub::Hub;
use methods::App;
use notifications::NoticeBell;
use papote_core::command::grant::CoreGrantStore;
use papote_core::command::output::OutputStore;
use papote_core::command::{CommandLimits, CommandPorts};
use papote_core::engine::{Engine, EngineConfig, Ports};
use papote_core::ids::IdGen;
use papote_core::keymap::{KeyBindingStore, Keymap};
use papote_core::notification::{NotificationStore, Notifications};
use papote_core::plugin::PluginHost;
use papote_core::plugin::activity_log::{ActivityLog, ActivitySink};
use papote_core::plugin::activity_store::ActivityStore;
use papote_core::plugin::browser::OriginDesk;
use papote_core::plugin::browser::screencast::{NoScreencasts, Screencasts};
use papote_core::plugin::refused_desk::RefusalDesk;
use papote_core::plugin::settings::SettingApprovalStore;
use papote_core::plugin::settings::service::SettingsService;
use papote_core::secret_store::SecretStore;
use papote_core::secret_store::service::SecretService;
use papote_core::store::Store;
use papote_core::time::Clock;
use papote_core::view::EventSink;
use papote_plugin_host::{BrowserLink, Catalog, ClaudeSource, Host, Sandbox, Secrets, Timeouts};
use provider_admin::ProviderAdmin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

/// `rtk` as the core's compactor, its version checked now in the background when there is a
/// runtime (else on the first compaction), so a missing or wrong `rtk` is logged at start.
fn rtk_checked_at_start(rtk: rtk::RtkCompactor) -> Arc<rtk::RtkCompactor> {
    let rtk = Arc::new(rtk);
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        let checked = rtk.clone();
        runtime.spawn(async move {
            // A failure is logged by the check and kept for every later compaction.
            let _ = checked.check().await;
        });
    }
    rtk
}

/// Wires the hub as the engine's and the plugin host's event sink, the providers' admin's
/// replaceable set as the engine's providers, and the host behind the
/// core's port and plugin gateway, and returns the methods' state. `plugins` are the plugins
/// found (see [`papote_plugin_host::Catalog::load`]); each runs in a workspace only once it is
/// added there. Call `app.plugins.load()` before serving, so the host knows what is added, and
/// `app.settings.load()`, so it knows the approvals of `sensitive` settings.
/// `sandbox` is how `backend.kind: "wasm"` plugins are started; without it they fail to start
/// and say why; with it the core's command tool (`papote.run_trimmed`) is served too, its
/// programs run under `sandbox.app_data` through `sandbox.proxy`, and `rtk` taken from
/// beside the runner (that is, beside the server), its pinned version checked at start. Call [`ActivityWriter::start`] on `app.activity_writer` before the plugins
/// load, so Activity resumes from what `stores.activity` holds.
pub fn app(
    mut stores: Stores,
    providers: Arc<ProviderAdmin>,
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGen>,
    config: EngineConfig,
    plugins: Catalog,
    mut sandbox: Option<Sandbox>,
) -> Arc<App> {
    let hub = Arc::new(Hub::default());
    // The sources read the same flags as the methods: one value, one file.
    if let Some(sources) = stores.sources.as_mut() {
        sources.experimental = stores.experimental.clone();
    }
    // The runners read secrets from the store, bound below once its service exists.
    let late_secrets = Arc::new(secret_methods::LateSecrets::default());
    // Where the host holds an agent's `open` of a host the person must allow, and the engine
    // finds it to raise the gate's card (Browser plugin, piece 4).
    let origins = Arc::new(OriginDesk::default());
    // Where the host holds an agent's `terminal.create` for the person when the approval mode
    // asks, and the engine finds it to raise the gate's card (Terminal plugin, Decision 3).
    let creates = Arc::new(papote_core::plugin::terminal::CreateDesk::default());
    // The same for an agent's `run.start` and `run.stop` (Runner plugin, Agent tools).
    let run_desk = Arc::new(papote_core::plugin::run::RunDesk::default());
    let mut terminals = None;
    // The streams of its pages' frames to the shell (piece 9), from the same browser.
    let mut screencasts = screencast_methods::Streams::new(stores.screencasts.clone());
    if let Some(s) = sandbox.as_mut() {
        s.secrets = Secrets(late_secrets.clone());
        // A runner's `claude.status`: the provider admin's detection, the store's plan reports.
        s.claude = ClaudeSource(Arc::new(claude_status::ServerClaudeStatus::new(
            stores.store.clone(),
            providers.clone(),
        )));
        // A runner's `browser.*` (the Browser plugin's core requests): one engine for the
        // server, on Papote's own profile under the data folder, started on first use.
        let engine = papote_browser::EngineConfig::new(&s.app_data);
        // The plugin's `browser` setting (a program to run) is per workspace but the engine is
        // one: each request offers its workspace's value, and the request that starts the
        // engine decides until its idle stop.
        let choice = engine.choice.clone();
        let browser = papote_browser::Browser::new(papote_browser::BrowserService::new(engine));
        screencasts = screencast_methods::Streams::new(browser.screencasts());
        s.browser = BrowserLink::new(Arc::new(browser))
            .with_origins(origins.clone())
            .with_program(Arc::new(move |program| choice.offer(program)));
        // A runner's `terminal.*`: one registry per workspace and plugin, kept by the app for
        // the widgets' wire too.
        let t = Arc::new(papote_plugin_host::Terminals::new(ids.clone()));
        // An agent's session is listed with its conversation's title, read at each listing.
        let titles = Arc::new(papote_plugin_host::StoreTitles(stores.store.clone()));
        s.terminal = papote_plugin_host::TerminalLink::new(t.clone())
            .with_creates(creates.clone())
            .with_titles(titles.clone());
        // A runner's `run.*`: one table of runs per workspace and plugin, ended with the
        // plugin's removal and the host's shutdown.
        let runs = papote_plugin_host::RunTables::new(ids.clone(), clock.clone());
        s.run = papote_plugin_host::RunLink::new(Arc::new(runs))
            .with_desk(run_desk.clone())
            .with_titles(titles);
        terminals = Some(t);
    }
    // What plugins reach goes to Activity, which publishes it on the hub; the rest of the
    // host's events go to the hub as they are.
    let activity = Arc::new(ActivityLog::new(clock.clone(), hub.clone()));
    let activity_writer = Arc::new(ActivityWriter::new(
        activity.clone(),
        stores.activity,
        stores.store.clone(),
    ));
    // A plugin's refusals reach the engine's desk too: in a tool call they become the turn's
    // `permission-refused` cards; outside any turn, a `notice` on the hub.
    // The bell: the engine raises into it; a plugin's notice reaches it through the desk.
    let bell = Arc::new(Notifications::new(
        stores.notifications,
        hub.clone(),
        clock.clone(),
        ids.clone(),
    ));
    // Every notice is kept in the bell too: a plugin refused, a program missing, the store
    // locked; so the bell offers its action (Detect again, Unlock) after a reload.
    let notices: Arc<dyn EventSink> = Arc::new(NoticeBell::new(hub.clone(), bell.clone()));
    let refusals = Arc::new(RefusalDesk::new(notices.clone()));
    let host_sink: Arc<dyn EventSink> =
        // Through `notices`, so a plugin's own `notice` is kept in the bell too.
        Arc::new(ActivitySink::new(notices.clone(), activity.clone()).with_refusals(refusals.clone()));
    // Grant changes (Always allow, plugin.revoke) are logged through the same sink.
    let grant_sink = host_sink.clone();
    let commands = sandbox.as_ref().map(|s| CommandPorts {
        runner: Arc::new(commands::ProcessCommands::new(
            &s.app_data,
            s.proxy.clone(),
            commands::into_log(activity.clone()),
        )),
        compactor: rtk_checked_at_start(rtk::RtkCompactor::new(
            s.runner.with_file_name(rtk::rtk_file_name()),
            &s.app_data,
        )),
        outputs: stores.outputs.clone(),
        grants: stores.core_grants.clone(),
        limits: CommandLimits::default(),
    });
    let host: Arc<dyn PluginHost> = Arc::new(Host::with_sandbox(
        plugins,
        host_sink,
        env!("CARGO_PKG_VERSION"),
        Timeouts::default(),
        sandbox,
    ));
    let settings = SettingsService::new(stores.store.clone(), host.clone(), stores.approvals);
    let secrets = Arc::new(SecretService::new(
        stores.secrets,
        host.clone(),
        notices,
        clock.clone(),
    ));
    late_secrets.bind(secrets.clone());
    let installs = install_pending::PendingInstalls::new(clock.clone(), ids.clone());
    let window_console = Arc::new(papote_core::window_console::WindowConsole::new(
        clock.clone(),
    ));
    let engine = Engine::new(
        Ports {
            store: stores.store,
            providers: providers.set(),
            plugins: host,
            clock,
            ids,
            sink: hub.clone(),
        },
        config,
    )
    .with_refusal_desk(refusals)
    .with_origin_desk(origins)
    .with_terminal_desk(creates)
    .with_run_desk(run_desk)
    .with_settings(settings.clone())
    .with_activity_sink(grant_sink)
    .with_notifications(bell.clone())
    .with_secret_source(secrets.clone())
    .with_window_console(window_console.clone())
    .with_agent_files(Arc::new(agent_files::DiskAgentFiles))
    .with_dev_loop(stores.dev_loop)
    .with_flag_source(stores.experimental.clone())
    .with_plugin_offers(Arc::new(plugin_offers::SourceOffers {
        sources: stores.sources.clone(),
        installed: stores.installed.clone(),
        experimental: stores.experimental.clone(),
    }))
    .with_workspace_folders(Arc::new(workspace_folders::DiskWorkspaceFolders::new(
        stores.general.clone(),
        stores.git.clone(),
    )));
    let engine = match commands {
        Some(ports) => engine.with_commands(ports),
        None => engine,
    };
    // A conversation let go may free an update the auto-update policy postponed.
    let engine = match &stores.sources {
        Some(sources) => engine.with_release_hook(sources.auto.release_hook()),
        None => engine,
    };
    let gateway = engine.plugin_gateway();
    let keymap = Keymap::new(stores.keys);
    let engine = Arc::new(engine);
    agent_files::start(Arc::downgrade(&engine), Arc::downgrade(&hub));
    let app = Arc::new(App {
        engine,
        hub,
        plugins: gateway,
        activity,
        activity_writer,
        keymap,
        settings,
        providers,
        notifications: bell,
        secrets,
        installed: stores.installed,
        sources: stores.sources,
        installs,
        experimental: stores.experimental,
        general: stores.general,
        screencasts,
        terminals,
        pty: Default::default(),
        window_console,
        watches: Default::default(),
    });
    if let Some(sources) = &app.sources {
        auto_updates::start(Arc::downgrade(&app), sources.auto.clone());
    }
    app
}

/// The stores the server is wired to: the core's records, the Activity log and the person's
/// key bindings. One SQLite database holds them all ([`Stores::sqlite`]).
pub struct Stores {
    /// Workspaces, conversations, messages, turns, cards, added plugins, agent defaults.
    pub store: Arc<dyn Store>,
    /// The plugins' Activity log.
    pub activity: Arc<dyn ActivityStore>,
    /// The person's own key bindings (Settings › Keyboard shortcuts).
    pub keys: Arc<dyn KeyBindingStore>,
    /// The person's approvals of `sensitive` plugin settings read from a workspace's file.
    pub approvals: Arc<dyn SettingApprovalStore>,
    /// The saved output of the core's command tool (`out_<n>`).
    pub outputs: Arc<dyn OutputStore>,
    /// The core's own grant per workspace, owner `papote`.
    pub core_grants: Arc<dyn CoreGrantStore>,
    /// The person's notifications, the bell.
    pub notifications: Arc<dyn NotificationStore>,
    /// The secret store (wiki: Secrets): one encrypted file, not in SQLite. [`Stores::sqlite`]
    /// gives none ([`papote_core::secret_store::NoStore`]); the binary sets the file's.
    pub secrets: Arc<dyn SecretStore>,
    /// The installed plugins (`plugin.installed`). [`Stores::sqlite`] gives none; the binary
    /// sets the app data folder's, the one its catalogue was loaded from.
    pub installed: Option<installed_methods::InstalledPlugins>,
    /// The saved plugin sources (`plugin.sources`). [`Stores::sqlite`] gives none; the binary
    /// sets the app data folder's.
    pub sources: Option<sources_methods::PluginSources>,
    /// The experimental flags. [`Stores::sqlite`] gives every flag off, in memory; the binary
    /// sets the data folder's `experimental.json`.
    pub experimental: Arc<experimental::Experimental>,
    /// Papote runs in its dev loop (`--dev-loop`): agents are offered
    /// `papote.request_restart`. Not a store, but set by the binary like the flags above, so
    /// [`app`] keeps its arguments. [`Stores::sqlite`] gives `false`.
    pub dev_loop: bool,
    /// The Papote-wide settings of this computer (Settings › General). [`Stores::sqlite`]
    /// gives the defaults in memory with no home folder, so nothing defaults to the person's
    /// own; the binary sets the data folder's `general.json`.
    pub general: Arc<general::General>,
    /// Where git is looked for when `papote.create_workspace` clones. Not a store either;
    /// [`Stores::sqlite`] gives this process's `PATH`.
    pub git: workspace_folders::GitSearch,
    /// The page streams of `screencast.*` when there is no sandbox: with one, its browser's
    /// streams replace them. Not a store either, but a port of [`app`] like those above.
    /// [`Stores::sqlite`] gives none ([`NoScreencasts`]): every `screencast.start` is refused.
    pub screencasts: Arc<dyn Screencasts>,
}

impl Stores {
    /// All over one SQLite store (its clones share one connection).
    pub fn sqlite(store: Arc<papote_store_sqlite::SqliteStore>) -> Self {
        Self {
            store: store.clone(),
            activity: store.clone(),
            keys: store.clone(),
            approvals: store.clone(),
            outputs: store.clone(),
            core_grants: store.clone(),
            notifications: store,
            secrets: Arc::new(papote_core::secret_store::NoStore),
            installed: None,
            sources: None,
            experimental: Arc::default(),
            dev_loop: false,
            general: Arc::new(general::General::in_memory(Default::default(), None)),
            git: Default::default(),
            screencasts: Arc::new(NoScreencasts),
        }
    }
}

/// Listens on `127.0.0.1:<port>` (0: the OS picks). Never on another interface.
pub async fn bind(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind(("127.0.0.1", port)).await
}

/// Accepts connections until the task is aborted. Each is checked against `token` and
/// `origins` before it opens.
pub fn serve(
    listener: TcpListener,
    app: Arc<App>,
    token: Token,
    origins: Vec<String>,
) -> std::io::Result<JoinHandle<()>> {
    let port = listener.local_addr()?.port();
    let gate = Arc::new(Gate {
        port,
        token,
        origins,
    });
    let next = AtomicU64::new(1);
    let unauthenticated = Arc::new(tokio::sync::Semaphore::new(connection::MAX_UNAUTHENTICATED));
    Ok(tokio::spawn(async move {
        let mut pause = AcceptPause::default();
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    pause.reset();
                    // Too many connections still before their handshake: drop this one (its
                    // socket closes here) rather than let idle ones use up the descriptors.
                    let Ok(seat) = unauthenticated.clone().try_acquire_owned() else {
                        eprintln!(
                            "papote-server: too many unauthenticated connections, one dropped"
                        );
                        continue;
                    };
                    let conn = next.fetch_add(1, Ordering::Relaxed);
                    let serving = connection::serve(app.clone(), gate.clone(), stream, conn, seat);
                    tokio::spawn(serving);
                }
                Err(e) => {
                    // A lasting error (out of file handles) fails every accept at once: wait
                    // before the next, rather than spin and flood the log.
                    let wait = pause.next();
                    eprintln!("papote-server: accept failed: {e}; retrying in {wait:?}");
                    tokio::time::sleep(wait).await;
                }
            }
        }
    }))
}

/// How long to wait after a failed `accept`: 10 ms, doubling up to a second while it keeps
/// failing, back to 10 ms after one succeeds.
#[derive(Debug, Default)]
struct AcceptPause {
    failures: u32,
}

impl AcceptPause {
    const FIRST: Duration = Duration::from_millis(10);
    const LONGEST: Duration = Duration::from_secs(1);

    fn next(&mut self) -> Duration {
        let wait = Self::FIRST
            .saturating_mul(1 << self.failures.min(16))
            .min(Self::LONGEST);
        self.failures = self.failures.saturating_add(1);
        wait
    }

    fn reset(&mut self) {
        self.failures = 0;
    }
}

#[cfg(test)]
mod accept_tests {
    use super::*;

    #[test]
    fn the_pause_after_failed_accepts_grows_to_a_second_and_resets() {
        let mut pause = AcceptPause::default();
        let waits: Vec<u128> = (0..9).map(|_| pause.next().as_millis()).collect();
        assert_eq!(waits, [10, 20, 40, 80, 160, 320, 640, 1000, 1000]);
        pause.reset();
        assert_eq!(pause.next(), Duration::from_millis(10));
    }
}
