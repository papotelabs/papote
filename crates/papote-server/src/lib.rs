//! The Papote sidecar: one WebSocket on 127.0.0.1 speaking JSON-RPC 2.0, wiring the SQLite
//! store and a provider to the core. The binary (`main.rs`) only reads its arguments and token.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod accept_pause;
mod account_methods;
pub mod account_views;
pub mod accounts;
mod activity_rpc;
mod activity_writer;
mod agent_files;
mod anthropic_key_watch;
pub(crate) mod atomic_file;
mod attachment_methods;
pub mod auth;
mod auto_updates;
mod automation_facts;
mod automation_lanes;
mod automation_methods;
mod automation_run;
mod automation_scheduler;
mod automation_upkeep;
mod background_methods;
pub mod boot_out;
pub mod builtin_source;
pub mod catalogue;
pub(crate) mod catalogue_mirrors;
mod claude_reading;
mod claude_status;
mod command_methods;
pub mod commands;
pub mod config;
mod connection;
mod conversation_rename;
mod core_methods;
pub mod data_lock;
mod demo;
mod error_data;
pub mod experimental;
mod experimental_methods;
mod feedback_methods;
pub mod file_staging;
pub mod folder_files;
mod folder_probe;
mod folder_sources;
mod folder_trash;
pub mod front;
pub mod front_limits;
mod fs_methods;
mod fs_read;
mod fs_rpc;
mod fs_watch;
pub mod general;
mod general_methods;
mod git_clone;
mod git_folder;
mod global_settings;
pub mod http;
mod hub;
pub mod idle_write;
mod install_local_copy;
mod install_methods;
mod install_pending;
mod install_rpc;
pub mod installed_methods;
mod joined_task;
mod keys_methods;
mod late_app;
mod learn_methods;
mod levels_methods;
mod listen;
pub mod local_sources;
pub mod log_throttle;
mod mcp_links;
mod mcp_methods;
pub mod methods;
pub mod network;
mod notifications;
pub mod os_signals;
mod outbox;
pub mod output_retention;
mod plugin_asks_methods;
mod plugin_call_progress;
mod plugin_conversations;
mod plugin_facts;
mod plugin_life_rpc;
pub mod plugin_loading;
mod plugin_methods;
mod plugin_offers;
mod plugin_reload_methods;
mod plugin_reveal;
mod plugin_rpc;
mod plugin_start_methods;
mod prepared_methods;
mod prepared_review_methods;
mod prepared_run_calls;
mod prepared_run_methods;
mod prepared_sources;
mod process_owners;
pub mod provider_admin;
pub mod provider_detect;
pub mod provider_factory;
pub mod provider_keyed;
mod provider_keyed_run;
mod provider_methods;
mod provider_refresh;
mod provider_status;
pub mod proxy_range;
mod pty_input;
pub mod pty_methods;
mod pty_rpc;
mod pty_sender;
pub mod push;
mod queue_methods;
pub mod rate_limit;
mod remote_methods;
mod remote_read;
mod remote_rpc;
mod rpc;
pub mod rtk;
mod screencast_methods;
mod screencast_rpc;
pub mod search_index;
pub mod seats;
mod secret_methods;
pub mod session_http;
pub mod sessions;
mod settings_methods;
pub mod shutdown;
mod source_add_methods;
mod source_add_rpc;
mod source_checks;
pub(crate) mod source_gate;
mod source_install_methods;
mod source_install_rpc;
pub mod sources_methods;
mod sources_rpc;
pub mod static_files;
mod stores;
mod stream_lanes;
pub mod system;
pub mod tls;
mod tools_methods;
mod updates_methods;
mod view_state_methods;
mod window_console_methods;
mod workspace_folder;
pub mod workspace_folders;
mod workspace_methods;

/// This build's version, as `hello`, an export and a plugin's `papote` range read it.
pub(crate) const PAPOTE_VERSION: &str = env!("CARGO_PKG_VERSION");

use activity_writer::ActivityWriter;
use hub::Hub;
pub use listen::{bind, bind_addr, build_front, serve, serve_front};
use methods::App;
use notifications::NoticeBell;
use papote_core::background::BackgroundRegistry;
use papote_core::command::{CommandLimits, CommandPorts};
use papote_core::engine::{Engine, EngineConfig, Ports};
use papote_core::ids::IdGen;
use papote_core::keymap::Keymap;
use papote_core::notification::Notifications;
use papote_core::plugin::PluginHost;
use papote_core::plugin::activity_log::{ActivityLog, ActivitySink};
use papote_core::plugin::browser::{BrowserSource, NoBrowser, OriginDesk};
use papote_core::plugin::refused_desk::RefusalDesk;
use papote_core::plugin::settings::service::SettingsService;
use papote_core::secret_store::service::SecretService;
use papote_core::time::Clock;
use papote_core::view::EventSink;
use papote_plugin_host::{BrowserLink, Catalog, Host, Sandbox, Secrets, Timeouts};
use provider_admin::ProviderAdmin;
use std::sync::Arc;
pub use stores::Stores;

/// Wires the hub as the engine's and the plugin host's event sink, the providers' admin's
/// replaceable set as the engine's providers, and the host behind the core's port and plugin
/// gateway, and returns the methods' state. `plugins` are the plugins
/// found (see [`papote_plugin_host::Catalog::load`]); each runs in a workspace only once it is
/// added there. Call `app.plugins.load()` before serving, so the host knows what is added, and
/// `app.settings.load()`, so it knows the approvals of `sensitive` settings.
/// `sandbox` is how `backend.kind: "wasm"` plugins are started; without it they fail to start
/// and say why; with it the core's command tool (`papote.run_trimmed`) is served too, its
/// programs run under `sandbox.app_data` through `sandbox.proxy`, and `rtk` taken from
/// beside the runner (that is, beside the server), its pinned version checked at start. Call
/// [`ActivityWriter::start`] on `app.activity_writer` before the plugins load, so Activity
/// resumes from what `stores.activity` holds.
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
    hub.tell_provider_changes(&providers); // every window follows the provider list
    // The status bar's tray: what Papote and the plugins do in the background, on the hub.
    let background = BackgroundRegistry::new(clock.clone(), ids.clone(), hub.clone());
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
    // The same browser, for the engine to close a conversation's page when it ends.
    let mut pages: Arc<dyn BrowserSource> = Arc::new(NoBrowser);
    if let Some(s) = sandbox.as_mut() {
        s.secrets = Secrets(late_secrets.clone());
        // A runner's `claude.status` and `provider.status`: the admin's detection, the plan reports.
        provider_status::link(s, stores.store.clone(), &providers);
        // A runner's `browser.*` (the Browser plugin's core requests): one engine for the
        // server, on Papote's own profile under the data folder, started on first use.
        // The plugin's `browser` setting (a program to run) is per workspace but the engine is
        // one: each request carries its workspace's value, and the request that starts the
        // engine decides until its idle stop.
        let engine = papote_browser::EngineConfig::new(&s.app_data);
        let browser = Arc::new(papote_browser::Browser::new(
            papote_browser::BrowserService::with_owners(engine, stores.owners.clone())
                .with_background(background.clone()),
        ));
        screencasts = screencast_methods::Streams::new(browser.screencasts());
        pages = browser.clone();
        s.browser = BrowserLink::new(browser).with_origins(origins.clone());
        // A runner's `terminal.*`: one registry per workspace and plugin, kept by the app for
        // the widgets' wire too.
        let t = papote_plugin_host::Terminals::new(ids.clone()).with_owners(stores.owners.clone());
        let t = Arc::new(t);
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
    // Web Push to a remote backend's browsers: off until a front door with a public origin
    // serves (`serve_front`); every new bell entry is offered to it through the bell's sink.
    let push = push::Push::new(
        stores.push,
        stores.secrets.clone(),
        stores.store.clone(),
        clock.clone(),
        ids.clone(),
    );
    // The bell: the engine raises into it; a plugin's notice reaches it through the desk.
    let bell = Arc::new(Notifications::new(
        stores.notifications,
        Arc::new(push::PushTap::new(hub.clone(), push.clone())),
        clock.clone(),
        ids.clone(),
    ));
    // Every notice is kept in the bell too: a plugin refused, a program missing, the store
    // locked; so the bell offers its action (Detect again, Unlock) after a reload.
    let notices: Arc<dyn EventSink> = Arc::new(NoticeBell::new(hub.clone(), bell.clone()));
    // A notice names the plugin as its manifest does, and none is raised for an item the
    // manifest marks optional: read from the host's catalogue, bound below once it exists.
    let late_facts = Arc::new(plugin_facts::LatePluginFacts::default());
    let refusals = Arc::new(RefusalDesk::new(notices.clone()).with_facts(late_facts.clone()));
    // Through `notices`, so a plugin's own `notice` is kept in the bell too.
    let host_sink: Arc<dyn EventSink> = Arc::new(
        ActivitySink::new(notices.clone(), activity.clone()).with_refusals(refusals.clone()),
    );
    // Grant changes (Always allow, plugin.revoke) are logged through the same sink.
    let grant_sink = host_sink.clone();
    let commands = sandbox.as_ref().map(|s| CommandPorts {
        runner: Arc::new(commands::ProcessCommands::new(
            &s.app_data,
            s.proxy.clone(),
            commands::into_log(activity.clone()),
        )),
        compactor: rtk::checked_at_start(rtk::RtkCompactor::new(
            s.runner.with_file_name(rtk::rtk_file_name()),
            &s.app_data,
        )),
        outputs: stores.outputs.clone(),
        limits: CommandLimits::default(),
    });
    let host = Host::with_sandbox(
        plugins,
        host_sink,
        PAPOTE_VERSION,
        Timeouts::default(),
        sandbox,
    );
    // What a plugin's runner reaches beyond its permissions waits on this desk for the engine's
    // turns: the agent's approval level answers, and the person when it asks.
    let grant_desk = Arc::new(papote_core::plugin::grant_desk::GrantDesk::default());
    host.set_grant_desk(grant_desk.clone());
    // A plugin's own `confirm.ask` waits here for the turn whose call it serves: always a card.
    let confirm_desk = Arc::new(papote_core::plugin::confirm_ask::ConfirmDesk::default());
    host.set_confirm_desk(confirm_desk.clone());
    host.set_background(background.clone()); // the plugins' activities, and the host's own
    // Who owns each process, for a power plugin (the Monitor): the plugins' own processes are
    // registered by the host, the conversations' described from the store.
    let owners = stores.owners.clone();
    let read = process_owners::described(owners.clone(), stores.store.clone());
    host.set_process_owners(owners, read);
    // A plugin's `conversation.*` and its workspace's name are the engine's, bound below.
    let late_conversations = Arc::new(plugin_conversations::LateConversations::default());
    host.set_conversations(late_conversations.clone());
    // A plugin's `automation.*`, the person's approvals and what the core tells the plugin.
    let automations = automation_methods::wire(&host, stores.automations.clone());
    let account_host = host.clone(); // its `account.*` reads the accounts' service, bound below
    let host = Arc::new(host);
    late_facts.bind(&host); // weakly: the host's sink holds the desk
    (stores.installed.iter()).for_each(|i| i.local.bind(&host)); // what shadows, live
    let host: Arc<dyn PluginHost> = host;
    let settings = SettingsService::new(stores.store.clone(), host.clone(), stores.approvals)
        .with_folders(stores.local_settings, Arc::new(folder_probe::DiskFolders));
    let view_state = papote_core::plugin::view_state::ViewStateService::new(
        stores.store.clone(),
        stores.view_states,
    );
    // A key saved or removed in the store (or the store locked, unlocked) re-checks where the
    // Anthropic API key is: Settings › Providers & models follows without a Detect.
    let key_watch = Arc::new(anthropic_key_watch::AnthropicKeyWatch::new(
        providers.clone(),
    ));
    let secrets = Arc::new(
        SecretService::new(stores.secrets, host.clone(), notices, clock.clone())
            .with_watcher(key_watch.clone()),
    );
    late_secrets.bind(secrets.clone());
    let installs = install_pending::PendingInstalls::new(clock.clone(), ids.clone());
    let window_console = Arc::new(papote_core::window_console::WindowConsole::new(
        clock.clone(),
    ));
    let links = mcp_links::wire_links(mcp_links::LinkParts {
        store: stores.links,
        secrets: secrets.clone(),
        records: stores.store.clone(),
        host: host.clone(),
        sink: hub.clone(),
        clock: clock.clone(),
    });
    let account_store = stores.accounts.clone();
    let account_ids = ids.clone();
    let account_records = stores.store.clone();
    let account_plugins = host.clone();
    let late = late_app::LateApp::default();
    // The workspaces' agent files, and the agent files of the plugins the host reads from a
    // folder of a workspace: a lesson may edit those at their source.
    let agent_files = Arc::new(agent_files::DiskAgentFiles::new(host.clone()));
    let engine = Engine::new(
        Ports {
            store: stores.store,
            providers: providers.set(),
            plugins: host,
            clock: clock.clone(),
            ids,
            sink: plugin_conversations::watched(hub.clone(), account_host.clone()),
        },
        config,
    )
    .with_refusal_desk(refusals)
    .with_grant_desk(grant_desk)
    .with_confirm_desk(confirm_desk)
    .with_background(background.clone())
    .with_levels(stores.levels.clone())
    .with_origin_desk(origins)
    .with_browser(pages)
    .with_terminal_desk(creates)
    .with_run_desk(run_desk)
    .with_settings(settings.clone())
    .with_activity_sink(grant_sink)
    // `papote.read_activity` reads the stored log, flushed first.
    .with_activity_reader(activity_writer.clone())
    .with_notifications(bell.clone())
    .with_secret_source(secrets.clone())
    // The security settings tools list the secrets' names and remove a value as
    // `secrets.clear` does, over the same service.
    .with_secret_names(secrets.clone())
    .with_window_console(window_console.clone())
    .with_agent_files(agent_files)
    .with_dev_loop(stores.dev_loop)
    .with_links(links.registry, links.refresh)
    // The `link-mcp` card makes links as `mcp.add` does, over the same ports.
    .with_link_ports(links.methods.admin.ports().clone())
    .with_flag_source(stores.experimental.clone())
    .with_accounts(account_store.clone()) // `account:<provider>` permissions resolve against them
    // The auto title reads Settings › General at each first message.
    .with_general_source(stores.general.clone())
    .with_plugin_offers(Arc::new(plugin_offers::SourceOffers {
        sources: stores.sources.clone(),
        installed: stores.installed.clone(),
        experimental: stores.experimental.clone(),
    }))
    .with_file_staging(stores.file_staging.clone())
    .with_folder_files(Arc::new(folder_files::DiskFolderFiles))
    .with_workspace_folders(Arc::new(
        workspace_folders::DiskWorkspaceFolders::new(stores.general.clone(), stores.git.clone())
            .with_background(background.clone()),
    ));
    // `papote.add_plugin_source` adds a local folder source as `plugin.sourceAdd` does, the
    // global settings tools change Papote's own settings, and a turn `papote.send_message`
    // starts is spawned, over the app, bound below once it exists.
    let engine = late.attach(engine);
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
    // Sign-out removes an account's grants through the gateway, as the person's revoke does.
    let accounts = accounts::wire_accounts(accounts::AccountParts {
        store: account_store,
        secrets: secrets.clone(),
        oauth: stores.account_oauth,
        grants: Arc::new(gateway.clone()),
        records: account_records,
        plugins: account_plugins,
        sink: hub.clone(),
        clock: clock.clone(),
        ids: account_ids,
    });
    account_host.set_accounts(Arc::new(accounts::PluginAccounts::new(
        accounts.service.clone(),
        stores.experimental.clone(),
    )));
    accounts::follow_grants(&accounts, &gateway);
    let keymap = Keymap::new(stores.keys);
    let engine = Arc::new(engine);
    late_conversations.bind(&engine);
    let automation_scheduler = automations.bind(&engine, clock.clone(), stores.general.clone());
    key_watch.bind(&automation_scheduler);
    agent_files::start(Arc::downgrade(&engine), Arc::downgrade(&hub));
    let app = Arc::new(App {
        automations: automations.service,
        automation_scheduler,
        clock,
        engine,
        hub,
        plugins: gateway,
        activity,
        activity_writer,
        background,
        keymap,
        settings,
        view_state,
        providers,
        notifications: bell,
        push,
        secrets,
        links: links.methods,
        accounts,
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
    late.bind(&app);
    if let Some(sources) = &app.sources {
        auto_updates::start(Arc::downgrade(&app), sources.auto.clone());
    }
    app
}
