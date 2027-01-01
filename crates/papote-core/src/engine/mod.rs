//! The Engine: the core's agent loop and the rules around it (send, answer a card, recover).
//!
//! The engine never spawns: [`Engine::send`] and [`Engine::answer_card`] save the change and
//! return the turn to run; the caller (the server) then awaits [`Engine::drive`] on its runtime.
//! Everything is saved before it is published, and saved after every message and tool result.

mod accessors;
mod add_plugin_source;
mod agent_defaults;
mod agent_defaults_tool;
mod agent_label;
mod agents;
mod agents_bound;
mod answer;
mod answer_images;
mod attachments;
mod auto_title;
mod bell;
mod bell_sentence;
mod beside;
mod call_agent;
mod call_answer;
mod call_card;
mod call_nested;
mod call_new;
mod call_start;
mod child_deleted;
mod child_gate;
mod child_notes;
mod child_notice;
mod choose;
mod command;
mod command_grant;
mod command_run;
mod command_scope;
mod command_words;
mod compact;
mod compact_title;
mod conversation_level_tool;
mod conversation_search;
mod conversation_tools;
mod core_gate;
mod core_tools;
mod create_workspace;
mod delete_conversation;
mod delete_workspace;
mod drive;
mod edit_conversation;
mod end;
mod error;
mod explain;
mod export;
mod feed;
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
mod in_force;
mod instruction_watch;
mod instructions;
mod last_reply;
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
mod live_choice;
mod model_log;
mod model_notice;
mod needs_you;
mod new_card;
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
mod place_wait;
mod plugin_asks;
mod plugin_call;
mod plugin_confirm;
mod plugin_list;
mod plugin_meta;
mod plugin_start;
mod plugin_tags;
mod prepared_delete;
mod prepared_draft;
mod prepared_review;
mod prepared_titles;
mod prepared_tools;
mod preset_conversation;
mod presets;
mod prompt_texts;
mod propose;
mod queue;
mod read_activity;
mod recover;
mod refused;
mod rename_tools;
mod restart_plugin;
mod risk_sizes;
mod run;
mod run_gate;
mod search_plugins;
mod secret;
mod secret_reveal;
mod security_hold;
mod security_settings_tool;
mod send;
mod send_message;
mod send_message_wait;
mod set_conversation_state;
mod settings;
mod settings_claude;
mod settings_command;
mod settings_reconfirm;
mod show_file;
mod shutdown;
mod side_call;
mod signal;
mod start;
mod start_pool;
mod start_tools;
mod stop;
mod stream_event;
mod streaming;
mod tag_tools;
mod terminal_gate;
mod tool_images;
mod tool_list;
mod tool_requests;
mod tool_step;
mod tools;
mod tools_changed;
mod turn_failed;
pub mod turn_watch;
mod unasked;
mod unattended;
mod views;
mod working_folder;
mod working_folder_queue;
mod workspace_hold;
mod workspaces;

#[cfg(test)]
mod tests;

pub use choose::Chosen;
pub use compact::Summariser;
pub use error::EngineError;
pub use file_attachments::FileUpload;
pub use learn::LearnEstimate;
pub use levels::{LevelEntry, LevelUses, LevelView, MAX_RULES};
pub use lifecycle::PurgeTimer;
pub use links::{LINK_FIRST_USE_NOTE, LINK_GATE_NOTE, LinkRefreshHook};
pub use plugin_start::StartRun;
pub use queue::Sent;
pub use risk_sizes::MAX_SIZE_ROWS;
pub use secret_reveal::{RevealError, Revealed};
pub use show_file::FilePart;
pub use unattended::OpenFailed;

use crate::attachment::ImageLimits;
use crate::conversation::{Conversation, Turn, Workspace};
use crate::ids::{ConversationId, IdGen, RunId, WorkspaceSlug};
use crate::plugin::secrets::{NoSecretStore, SecretSource};
use crate::plugin::{PluginHost, gateway::PluginGateway, refused_desk::RefusalDesk};
use crate::store::Store;
use crate::time::{Clock, Timestamp};
use crate::view::EventSink;
use crate::{not_found::NotFoundReason, providers::ProviderSet};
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
    /// server, each with the turn that last did (`None`: to be asked again at the next drive).
    /// `resolve` is asked once per turn; a conversation listed here goes on when it fails
    /// ([`working_folder`]). In memory.
    folders_known: Mutex<HashMap<ConversationId, Option<RunId>>>,
    /// One `<handler>.create` or `.resolve` at a time per filler ([`working_folder_queue`]).
    /// In memory.
    folder_creates: working_folder_queue::FolderCreates,
    /// The instruction files of each workspace folder as last read, to tell the person of a
    /// change they did not make ([`instruction_watch`]). In memory.
    instruction_seen: Mutex<instruction_watch::SeenFiles>,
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
    /// Told of every deletion, to purge it when its window ends ([`Engine::with_purge_timer`]).
    purge_timer: Option<Arc<dyn lifecycle::PurgeTimer>>,
    /// What an attached image is held to ([`Engine::with_image_limits`]).
    image_limits: ImageLimits,
    /// Where attached files wait until placed ([`Engine::with_file_staging`]); none by default,
    /// so every file is refused.
    file_staging: Arc<dyn crate::attachment::file::FileStaging>,
    /// Where `papote.show_file` reads the working folder's files ([`Engine::with_folder_files`]);
    /// none by default, so the tool answers that it is not available.
    folder_files: Arc<dyn crate::show_file::FolderFiles>,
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
    /// Where `papote.read_activity` reads the stored log ([`Engine::with_activity_reader`]).
    activity_reader: Arc<dyn crate::read_activity::ActivityReader>,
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
    /// What bounds a `papote.send_message` wait; `None`: `wait` is refused
    /// ([`Engine::with_timer`]).
    timer: Option<Arc<dyn crate::time::Timer>>,
    /// The `papote.send_message` waits in progress ([`send_message_wait`]). In memory.
    waits: send_message_wait::Waits,
    /// Which conversations started another ([`start`]). In memory.
    started: start::StartedCache,
    /// What the notices of started conversations remember ([`child_notice`]). In memory.
    child_notes: child_notes::ChildNotes,
    accounts: Option<Arc<dyn crate::accounts::AccountStore>>, // [`Engine::with_accounts`]
    /// Where the engine's own long work shows, a compaction or an automation's run
    /// ([`Engine::with_background`]); records nothing by default.
    background: Arc<crate::background::BackgroundRegistry>,
    /// The conversations whose start waits for a process slot ([`place_wait`]). In memory.
    place_waits: place_wait::PlaceWaits,
    /// The plugins' items on conversations: one change at a time, and the last written
    /// ([`plugin_meta`]). In memory.
    meta: plugin_meta::MetaDesk,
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
            folder_creates: Mutex::default(),
            instruction_seen: Mutex::default(),
            commands: None,
            notifications: None,
            agent_files: Arc::new(crate::agent_file::NoAgentFiles),
            folders: Arc::new(crate::create_workspace::NoWorkspaceFolders),
            undo_window_ms: lifecycle::DEFAULT_UNDO_WINDOW_MS,
            purge_timer: None,
            image_limits: ImageLimits::default(),
            file_staging: Arc::new(crate::attachment::file::NoFileStaging),
            folder_files: Arc::new(crate::show_file::NoFolderFiles),
            file_names: Default::default(),
            streaming: Default::default(),
            closing: signal::Flag::default(),
            on_release: None,
            dev_loop: false,
            flag_source: Arc::new(crate::experimental::ExperimentalFlags::default()),
            offers: Arc::new(crate::plugin::offers::NoPluginOffers),
            folder_sources: Arc::new(crate::plugin::folder_sources::NoFolderSources),
            window_console,
            activity_reader: Arc::new(crate::read_activity::NoActivityReader),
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
            timer: None,
            waits: Default::default(),
            started: Default::default(),
            child_notes: Default::default(),
            accounts: None,
            background: crate::background::BackgroundRegistry::detached(),
            place_waits: Default::default(),
            meta: Default::default(),
        }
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
}

/// A serde unit variant's wire name (`rate-limit`, `retry`), for texts; its debug form if
/// it has no serde name (never, for the enums named so).
fn wire<T: serde::Serialize + std::fmt::Debug>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => name,
        _ => format!("{value:?}"),
    }
}
