//! The Engine: the core's agent loop and the rules around it (send, answer a card, recover).
//!
//! The engine never spawns: [`Engine::send`] and [`Engine::answer_card`] save the change and
//! return the turn to run; the caller (the server) then awaits [`Engine::drive`] on its runtime.
//! Everything is saved before it is published, and saved after every message and tool result.

mod add_plugin_source;
mod agent_defaults;
mod agent_defaults_tool;
mod agents;
mod answer;
mod attachments;
mod auto_title;
mod bell;
mod beside;
mod call_agent;
mod call_answer;
mod call_card;
mod call_nested;
mod call_new;
mod call_start;
mod choose;
mod command;
mod command_grant;
mod command_run;
mod command_words;
mod compact;
mod compact_title;
mod conversation_level_tool;
mod conversation_tools;
mod core_tools;
mod create_workspace;
mod delete_workspace;
mod drive;
mod end;
mod error;
mod explain;
mod export;
mod feedback;
mod file_attachments;
mod find_place;
mod gate;
mod global_settings_tool;
mod grant_hold;
mod grant_hold_account;
mod hold;
mod home;
mod images;
mod instructions;
mod learn;
mod learn_answer;
mod learn_read;
mod learn_tools;
mod lending;
mod level_answer;
mod level_move;
mod levels;
mod lifecycle;
mod link_call;
mod link_mcp;
mod links;
mod model_notice;
mod notify_tools;
mod origin_gate;
mod output_retention;
mod outside;
mod outside_calls;
mod outside_events;
mod outside_prompt;
mod outside_queue;
mod pause;
mod permission_accounts;
mod permission_tools;
mod plugin_asks;
mod plugin_call;
mod plugin_confirm;
mod plugin_tags;
mod prepared_review;
mod presets;
mod propose;
mod queue;
mod recover;
mod refused;
mod restart_plugin;
mod risk_sizes;
mod run;
mod run_gate;
mod search_plugins;
mod secret_reveal;
mod security_hold;
mod security_settings_tool;
mod send;
mod send_message;
mod settings;
mod settings_claude;
mod settings_command;
mod settings_reconfirm;
mod shutdown;
mod side_call;
mod signal;
mod start;
mod start_tools;
mod stop;
mod streaming;
mod tag_tools;
mod terminal_gate;
mod tool_images;
mod tool_list;
mod tool_requests;
mod tools;
mod turn_failed;
pub mod turn_watch;
mod unattended;
mod views;
mod working_folder;
mod workspace_hold;
mod workspaces;

#[cfg(test)]
mod tests;

pub use compact::Summariser;
pub use error::EngineError;
pub use file_attachments::FileUpload;
pub use learn::LearnEstimate;
pub use levels::{LevelEntry, LevelUses, LevelView, MAX_RULES};
pub use links::{LINK_FIRST_USE_NOTE, LINK_GATE_NOTE, LinkRefreshHook};
pub use queue::Sent;
pub use risk_sizes::MAX_SIZE_ROWS;
pub use secret_reveal::{RevealError, Revealed};
pub use unattended::OpenFailed;

use crate::attachment::ImageLimits;
use crate::card::{CORE_OWNER, Card, CardBody, CardStatus};
use crate::conversation::{Conversation, Turn, Workspace};
use crate::ids::{CardId, ConversationId, IdGen, RunId, ToolCallId, WorkspaceSlug};
use crate::plugin::secrets::{NoSecretStore, SecretSource};
use crate::plugin::{PluginHost, gateway::PluginGateway, refused_desk::RefusalDesk};
use crate::store::{ChangeSet, Store};
use crate::time::{Clock, Timestamp};
use crate::view::{EventSink, PatchOp, Topic};
use crate::{not_found::NotFoundReason, path, providers::ProviderSet};
use std::{collections::HashMap, sync::Arc, sync::Mutex};

/// Papote's rules for every agent: layer 1 of the instructions
/// ([`crate::instructions::Layers`]), the text of the shipped file `rules.md`
/// ([`crate::agents::RULES`]). It does not say who the agent is: the workspace and its
/// plugins' notes follow it, built at each step, then the agent's own layer 4 (the body of its
/// file: the Assistant's is `agents/assistant.md`).
pub const DEFAULT_SYSTEM_PROMPT: &str = crate::agents::RULES;

/// What the engine runs with.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineConfig {
    /// Layer 1 of the instructions, Papote's rules; the engine adds the other layers at each
    /// step.
    pub system_prompt: String,
    /// Output token cap per model call.
    pub max_tokens: u32,
}

/// The ports the engine uses.
#[derive(Clone)]
pub struct Ports {
    /// Persistence.
    pub store: Arc<dyn Store>,
    /// The offered providers, a handle replaced whole by Detect; the first runs new
    /// conversations, on its default model.
    pub providers: ProviderSet,
    /// Plugins' tools ([`crate::plugin::NoPlugins`] when there are none).
    pub plugins: Arc<dyn PluginHost>,
    /// Time.
    pub clock: Arc<dyn Clock>,
    /// Fresh ids.
    pub ids: Arc<dyn IdGen>,
    /// Where changes are published.
    pub sink: Arc<dyn EventSink>,
}

/// The agent loop and conversation rules.
pub struct Engine {
    ports: Ports,
    config: EngineConfig,
    /// Conversations an action holds; with the signals of the turn when the loop drives one,
    /// so [`Engine::stop`] can reach it.
    busy: Mutex<hold::Busy>,
    /// The way plugins are added to a workspace: the add-plugin card's **Add** goes through
    /// the same gateway, and the same per-workspace hold, as `plugin.add`.
    gateway: PluginGateway,
    /// Where the refusals of plugin tool calls are kept for their turn
    /// ([`Engine::with_refusal_desk`]).
    refusals: Arc<RefusalDesk>,
    /// Where a plugin's not-listed access waits during a tool call for this turn's approval
    /// level ([`Engine::grant_desk`], [`grant_hold`]).
    grants: Arc<crate::plugin::grant_desk::GrantDesk>,
    /// Where a plugin's own `confirm.ask` waits during its tool call for the person
    /// ([`Engine::confirm_desk`], [`plugin_confirm`]).
    confirms: Arc<crate::plugin::confirm_ask::ConfirmDesk>,
    /// The approval levels the person has ([`Engine::with_levels`]), read when a turn starts.
    levels: Arc<dyn crate::approval_levels::LevelStore>,
    /// Where the plugin host holds an agent's `open` for the person, and what **Allow once**
    /// lent each conversation's page ([`Engine::with_origin_desk`]).
    origins: Arc<crate::plugin::browser::OriginDesk>,
    /// The browser whose conversation pages are closed when their conversation ends or is
    /// purged ([`Engine::with_browser`]); none by default.
    browser: Arc<dyn crate::plugin::browser::BrowserSource>,
    /// Where the plugin host holds an agent's `terminal.create` for the person when the
    /// approval mode asks ([`Engine::with_terminal_desk`]).
    terminals: Arc<crate::plugin::terminal::CreateDesk>,
    /// The same for an agent's `run.start`, and its `run.stop` of another's run
    /// ([`Engine::with_run_desk`]).
    runs: Arc<crate::plugin::run::RunDesk>,
    /// Where **Always allow** saves a host into `allowedHosts` as the person's own save, so a
    /// `sensitive` setting records the approval with the value ([`Engine::with_settings`]);
    /// `None`: written to the file alone, which a `sensitive` setting refuses.
    settings: Option<crate::plugin::settings::service::SettingsService>,
    /// What **Allow once** and never-ask lent, the plugin calls they reach, and the notes for
    /// the next step ([`lending`], [`refused`]).
    permits: Mutex<lending::Permits>,
    /// Where `papote.show_secret` checks a secret is set ([`Engine::with_secret_source`]).
    secrets: Arc<dyn SecretSource>,
    /// When each conversation last raised notifications, for `papote.notify`'s rate limit.
    /// In memory: a restart forgets it; a conversation leaves it once its minute has passed
    /// ([`crate::notify::take_slot_of`]).
    notified: Mutex<HashMap<ConversationId, Vec<Timestamp>>>,
    /// The conversations whose own working folder was made or found again in this run of the
    /// server: `resolve` is asked once a session ([`working_folder`]). In memory.
    folders_known: Mutex<std::collections::HashSet<ConversationId>>,
    /// The ports of the command tools (`papote.run_trimmed` and its two companions); `None`:
    /// they are neither offered nor served ([`Engine::with_commands`]).
    commands: Option<Arc<crate::command::CommandPorts>>,
    /// The person's bell, where turns that need them or finished and `papote.notify` calls
    /// are raised; `None`: nothing is raised ([`Engine::with_notifications`]).
    notifications: Option<Arc<crate::notification::Notifications>>,
    /// Where a workspace's agent files are read ([`Engine::with_agent_files`]).
    agent_files: Arc<dyn crate::agent_file::AgentFiles>,
    /// Where `papote.create_workspace` makes its folder and `workspace.delete` trashes it
    /// ([`Engine::with_workspace_folders`]).
    folders: Arc<dyn crate::create_workspace::WorkspaceFolders>,
    /// How long a deletion may be undone, in milliseconds ([`Engine::with_undo_window`]).
    undo_window_ms: i64,
    /// What an attached image is held to ([`Engine::with_image_limits`]).
    image_limits: ImageLimits,
    /// Where attached files wait until placed ([`Engine::with_file_staging`]); none by default,
    /// so every file is refused.
    file_staging: Arc<dyn crate::attachment::file::FileStaging>,
    /// The names being given to files whose record is not saved yet ([`file_attachments`]).
    file_names: file_attachments::NamesInFlight,
    /// The answers still streaming, as published so far ([`Engine::with_streaming`]).
    streaming: streaming::Streaming,
    /// Raised once by [`Engine::begin_shutdown`]: no conversation is held after it, so no
    /// action or turn starts while the server stops.
    closing: signal::Flag,
    /// Told each time a conversation is let go ([`Engine::with_release_hook`]).
    on_release: Option<turn_watch::ReleaseHook>,
    /// Papote runs in its dev loop, which rebuilds and relaunches it when asked:
    /// `papote.request_restart` is offered ([`Engine::with_dev_loop`]).
    dev_loop: bool,
    /// The experimental flags, read at each use: with `experimentalPlugins` off, plugins whose
    /// manifest says `experimental` are not proposable; with `mcpServers` off, no MCP link is
    /// read, lent or made ([`Engine::with_flag_source`]).
    flag_source: Arc<dyn crate::experimental::FlagSource>,
    /// What the enabled sources offer, for `papote.search_plugins` ([`Engine::with_plugin_offers`]).
    offers: Arc<dyn crate::plugin::offers::PluginOffers>,
    /// The disk and the sources for `papote.add_plugin_source` and
    /// `papote.reload_plugin_source` ([`Engine::with_folder_sources`]).
    folder_sources: Arc<dyn crate::plugin::folder_sources::FolderSources>,
    /// What the person's window reported to its console, for `papote.window_console`
    /// ([`Engine::with_window_console`]). In memory; empty by default.
    window_console: Arc<crate::window_console::WindowConsole>,
    /// One change of a workspace's record or presets at a time ([`workspace_hold`]).
    workspace_locks: workspace_hold::WorkspaceLocks,
    /// One change of the approval levels or the Risk sizes at a time ([`security_hold`]).
    security_lock: security_hold::SecurityLock,
    /// The MCP links' registry and each turn's frozen snapshot ([`Engine::with_links`]).
    links: links::EngineLinks,
    /// What became of the person's queued messages: read, handed over or taken back
    /// ([`queue`]).
    queue: signal::QueueDesk,
    /// The Papote-wide settings, read at each use ([`Engine::with_general_source`]).
    general: Arc<dyn crate::general::GeneralSource>,
    /// The first turns whose conversation waits for a model's title ([`auto_title`]).
    title_jobs: auto_title::TitleJobs,
    /// How often each plugin proposed a conversation or notified, for their limits
    /// ([`plugin_asks`]). In memory.
    asks: plugin_asks::AskRates,
    /// The automations' runs going on ([`unattended`]): what each is told, why it failed, and
    /// the monthly budget each is checked against ([`Engine::with_month_budget`]).
    unattended: unattended::Unattended,
    /// Papote's own settings, read and changed by the two global settings tools
    /// ([`Engine::with_global_settings`]).
    global_settings: Arc<dyn crate::global_settings::GlobalSettings>,
    /// The secrets' names and the removal of a value, for the two security settings tools
    /// ([`Engine::with_secret_names`]); `None`: their `secrets` section is not available.
    secret_names: Option<Arc<dyn crate::security_settings::SecretNames>>,
    /// The whole plan behind each settings card shown, for when its call resumes
    /// ([`settings_reconfirm`]). In memory.
    shown_plans: settings_reconfirm::ShownPlans,
    /// What drives the turn a `papote.send_message` starts in an idle conversation; `None`:
    /// the tool is neither offered nor served ([`Engine::with_turn_starter`]).
    turn_starter: Option<Arc<dyn crate::send_message::TurnStarter>>,
    /// Which conversations started another ([`start`]). In memory.
    started: start::StartedCache,
    accounts: Option<Arc<dyn crate::accounts::AccountStore>>, // [`Engine::with_accounts`]
}

impl Engine {
    /// An engine over `ports`.
    pub fn new(ports: Ports, config: EngineConfig) -> Self {
        let gateway = PluginGateway::new(
            ports.store.clone(),
            ports.plugins.clone(),
            ports.clock.clone(),
        )
        .with_sink(ports.sink.clone());
        let window_console = Arc::new(crate::window_console::WindowConsole::new(
            ports.clock.clone(),
        ));
        Self {
            gateway,
            ports,
            config,
            busy: Mutex::new(HashMap::new()),
            refusals: Arc::default(),
            grants: Arc::default(),
            confirms: Arc::default(),
            levels: Arc::new(crate::approval_levels::NoLevels),
            origins: Arc::default(),
            browser: Arc::new(crate::plugin::browser::NoBrowser),
            terminals: Arc::default(),
            runs: Arc::default(),
            settings: None,
            permits: Mutex::default(),
            secrets: Arc::new(NoSecretStore),
            notified: Mutex::default(),
            folders_known: Mutex::default(),
            commands: None,
            notifications: None,
            agent_files: Arc::new(crate::agent_file::NoAgentFiles),
            folders: Arc::new(crate::create_workspace::NoWorkspaceFolders),
            undo_window_ms: lifecycle::DEFAULT_UNDO_WINDOW_MS,
            image_limits: ImageLimits::default(),
            file_staging: Arc::new(crate::attachment::file::NoFileStaging),
            file_names: Default::default(),
            streaming: Default::default(),
            closing: signal::Flag::default(),
            on_release: None,
            dev_loop: false,
            flag_source: Arc::new(crate::experimental::ExperimentalFlags::default()),
            offers: Arc::new(crate::plugin::offers::NoPluginOffers),
            folder_sources: Arc::new(crate::plugin::folder_sources::NoFolderSources),
            window_console,
            workspace_locks: Mutex::default(),
            security_lock: Default::default(),
            links: Default::default(),
            queue: Default::default(),
            general: Arc::new(crate::general::GeneralSettings::default()),
            title_jobs: Default::default(),
            asks: Default::default(),
            unattended: Default::default(),
            global_settings: Arc::new(crate::global_settings::NoGlobalSettings),
            secret_names: None,
            shown_plans: Default::default(),
            turn_starter: None,
            started: Default::default(),
            accounts: None,
        }
    }

    /// Where the experimental flags are read; by default the defaults (experimental plugins
    /// and MCP servers off, so [`Engine::with_links`] alone lends nothing). The server gives
    /// its live holder, so Settings › Experimental counts from the next step.
    pub fn with_flag_source(mut self, source: Arc<dyn crate::experimental::FlagSource>) -> Self {
        self.flag_source = source;
        self
    }

    /// Whether Papote runs in its dev loop (the server's `--dev-loop`): `papote.request_restart`
    /// is then offered to every agent its file allows, and served. Off by default.
    pub fn with_dev_loop(mut self, on: bool) -> Self {
        self.dev_loop = on;
        self
    }

    /// The plugin gateway over the engine's store and host, for the server's `plugin.*`
    /// methods. Clones share the per-workspace hold.
    pub fn plugin_gateway(&self) -> PluginGateway {
        self.gateway.clone()
    }

    /// The engine's providers, for Detect and `providers.setDefault` to replace: a new set
    /// applies to new conversations and the next turns, never to a turn already running.
    pub fn provider_set(&self) -> ProviderSet {
        self.ports.providers.clone()
    }

    /// The desk the plugin host's activities must reach for refusals to raise cards: hand it
    /// to [`crate::plugin::activity_log::ActivitySink::with_refusals`].
    pub fn refusal_desk(&self) -> Arc<RefusalDesk> {
        self.refusals.clone()
    }

    /// Uses `desk` for what a plugin's code reaches beyond its permissions during a tool call:
    /// the plugin host (`papote_plugin_host::Host::set_grant_desk`) asks it, this engine's turns
    /// answer ([`grant_hold`]). Without it nothing is asked.
    pub fn with_grant_desk(mut self, desk: Arc<crate::plugin::grant_desk::GrantDesk>) -> Self {
        self.grants = desk;
        self
    }

    /// The desk of [`Engine::with_grant_desk`].
    pub fn grant_desk(&self) -> Arc<crate::plugin::grant_desk::GrantDesk> {
        self.grants.clone()
    }

    /// Every workspace.
    pub async fn workspaces(&self) -> Result<Vec<Workspace>, EngineError> {
        Ok(self.ports.store.workspaces().await?)
    }

    /// `Ok` when the workspace exists; [`EngineError::NotFound`] (`unknown-workspace`) when not.
    /// For the readers that keep nothing of the workspace themselves, such as Activity.
    pub async fn check_workspace(&self, slug: &WorkspaceSlug) -> Result<(), EngineError> {
        self.workspace(slug).await.map(|_| ())
    }

    async fn workspace(&self, slug: &WorkspaceSlug) -> Result<Workspace, EngineError> {
        self.ports.store.workspace(slug).await?.ok_or_else(|| {
            EngineError::not_found(
                NotFoundReason::UnknownWorkspace,
                format!("workspace {slug}"),
            )
        })
    }

    async fn conversation(&self, id: &ConversationId) -> Result<Conversation, EngineError> {
        self.ports.store.conversation(id).await?.ok_or_else(|| {
            EngineError::not_found(
                NotFoundReason::UnknownConversation,
                format!("conversation {id}"),
            )
        })
    }

    async fn turn(&self, id: &RunId) -> Result<Turn, EngineError> {
        self.ports.store.turn(id).await?.ok_or_else(|| {
            EngineError::not_found(NotFoundReason::UnknownTurn, format!("turn {id}"))
        })
    }

    /// Saves `changes` in one transaction, then publishes the turns it saved
    /// (`set ["turns", id]` on their conversation's topic): every turn saved reaches the
    /// views here, so no caller can forget to. The other records are published by the callers.
    async fn commit(&self, changes: ChangeSet) -> Result<(), EngineError> {
        let turns = changes.turns.clone();
        self.ports.store.commit(changes).await?;
        for turn in &turns {
            self.ports.sink.publish(
                &Topic::Conversation(turn.conversation_id.clone()),
                vec![PatchOp::set(path!["turns", turn.id.to_string()], turn)],
            );
        }
        Ok(())
    }

    /// A pending card the core raises (no tool call) or a tool's card. A `confirmation`'s
    /// action, details and plain text are made [`crate::card_text::visible`] here, whichever
    /// gate built them, so no hidden character reaches the card the person judges.
    fn new_card(
        &self,
        turn: &Turn,
        call: Option<ToolCallId>,
        body: CardBody,
        fallback: String,
    ) -> Card {
        let (body, fallback) = match body {
            CardBody::Confirmation(data) => (
                CardBody::Confirmation(crate::card_text::shown(data)),
                crate::card_text::visible(&fallback),
            ),
            other => (other, fallback),
        };
        Card {
            id: CardId::generate(self.ports.ids.as_ref()),
            conversation_id: turn.conversation_id.clone(),
            owner: CORE_OWNER.to_owned(),
            tool_call_id: call,
            turn_id: turn.id.clone(),
            created_at: self.ports.clock.now(),
            settled_at: None,
            body,
            fallback,
            status: Some(CardStatus::Pending),
            outcome: None,
        }
    }
}

/// A serde unit variant's wire name (`rate-limit`, `retry`), for texts; its debug form if
/// it has no serde name (never, for the enums named so).
fn wire<T: serde::Serialize + std::fmt::Debug>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => name,
        _ => format!("{value:?}"),
    }
}
