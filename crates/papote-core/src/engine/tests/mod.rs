//! Engine tests over the fakes: a scripted provider, a memory store, a fixed clock.

mod activity_settings;
mod add_plugin_source_card;
mod add_plugin_source_tool;
mod add_plugin_source_world;
mod agent_defaults;
mod agent_defaults_tool;
mod agent_switch;
mod agent_writer;
mod agents;
mod answer_hold;
mod answer_hostile;
mod answer_images;
mod attachments;
mod auto_title;
mod avatar;
mod background;
mod bell;
mod bound_recorded;
mod call_agent;
mod call_card;
mod call_folder;
mod call_level;
mod call_notice;
mod call_notice_limits;
mod call_notice_own;
mod call_notice_quiet;
mod call_start;
mod call_start_chain;
mod call_start_nested;
mod call_start_pool;
mod call_start_wait;
mod caps;
mod child_gate;
mod choose;
mod claude_limits;
mod command;
mod command_gate;
mod command_gate_once;
mod command_limits;
mod command_loopback;
mod command_missing;
mod command_output;
mod compact;
mod compact_outside;
mod compact_title;
mod confirm_notify;
mod confirmation_step;
mod conversation_level;
mod conversation_tools;
mod core_gate;
mod create_workspace;
mod create_workspace_outside;
mod delete_conversation;
mod delete_gone;
mod delete_workspace_tool;
mod edit_conversation;
mod end;
mod end_card;
mod end_runs;
mod explain;
mod fail_closed;
mod feed_activity;
mod feedback;
mod file_attachments;
mod find_place;
mod global_settings_tool;
mod grant_hold;
mod grant_hold_account;
mod handoff_bound;
mod holds;
mod home;
mod hot_switch;
mod housekeeping;
mod images;
mod instruction_watch;
mod instructions;
mod instructions_setup;
mod instructions_size;
mod last_reply;
mod learn;
mod learn_agent_writer;
mod learn_hostile;
mod learn_sources;
mod lending;
mod lent_slots_tool;
mod levels;
mod levels_scope;
mod lifecycle;
mod link_mcp;
mod links;
mod mcp_servers_flag;
mod memory;
mod message_author;
mod model_activity;
mod model_notice;
mod needs_you;
mod nested_stack;
mod never_ask;
mod next_message;
mod origin_gate;
mod origin_lend_end;
mod outside;
mod outside_agent;
mod outside_cost;
mod outside_fake;
mod outside_folder;
mod outside_hostile;
mod outside_purge;
mod outside_steps;
mod permission_accounts;
mod permission_steps;
mod permission_tools;
mod place_wait;
mod plan_cost;
mod plugin_asks;
mod plugin_confirm;
mod plugin_gate;
mod plugin_gate_allow;
mod plugin_list;
mod plugin_meta;
mod plugin_meta_races;
mod plugin_start;
mod plugin_tags;
mod plugins;
mod prepared_core_tools;
mod prepared_core_tools_gate;
mod prepared_core_tools_wait;
mod prepared_draft;
mod prepared_review;
mod prepared_tools;
mod presets;
mod presets_upgrade;
mod prompt_sources;
mod prompt_texts;
mod propose;
mod propose_experimental;
mod propose_install;
mod queue;
mod queue_outside;
mod read_gate;
mod read_page_settings;
mod refusal_steps;
mod refused;
mod refused_kept;
mod reload_gate;
mod reload_plugin_source_tool;
mod rename_other;
mod request_restart;
mod request_tool;
mod request_tool_live;
mod request_tool_outside;
mod request_tool_unnamed;
mod restart;
mod restart_plugin_tool;
mod run_gate;
mod run_gate_program;
mod run_gate_terminal;
mod search_plugins;
mod secret;
mod secret_reveal;
mod secret_review;
mod security_settings_hold;
mod security_settings_secrets;
mod security_settings_tool;
mod send_message;
mod send_message_gate;
mod send_message_offer;
mod send_message_wait;
mod send_message_wait_reads;
mod set_conversation_state;
mod settings;
mod settings_agent;
mod settings_hostile;
mod settings_reconfirm;
mod settings_tool;
mod show_file;
mod shutdown;
mod started_cache;
mod started_only_request;
mod stop;
mod streaming;
mod tab_turn_end;
mod tag_other;
mod terminal_gate;
mod timing;
mod tool_calls_hostile;
mod tool_images;
mod tools_changed_outside;
mod tools_changed_siblings;
mod tools_changed_waits;
mod turn;
mod turn_failed;
mod turn_watch;
mod unattended;
mod unattended_cleanup;
mod unattended_ends;
mod upfront;
mod window_console;
mod working_folder;
mod working_folder_closed;
mod working_folder_gone;
mod working_folder_load;
mod working_folder_resolve;
mod workspace_delete_folder;
mod workspace_hold;
mod workspace_levels_leftover;
mod workspace_plugin_files;
mod workspaces;

use super::{DEFAULT_SYSTEM_PROMPT, Engine, EngineConfig, Ports};
use crate::card::{Card, CardStatus};
use crate::conversation::{Conversation, Turn, Workspace, WorkspaceSettings};
use crate::fakes::{
    CountingIds, FakeClock, MemoryStore, RecordingSink, ScriptedProvider, block_on,
};
use crate::ids::{ConversationId, RunId, WorkspaceSlug};
use crate::message::Message;
use crate::plugin::fake::FakePlugins;
use crate::providers::Providers;
use crate::store::{ChangeSet, Store};
use crate::view::Topic;
use serde_json::{Value, json};
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::Arc;
use std::task::Poll;

pub(super) struct World {
    pub engine: Engine,
    pub store: Arc<MemoryStore>,
    pub provider: Arc<ScriptedProvider>,
    pub sink: Arc<RecordingSink>,
    pub ids: Arc<CountingIds>,
    pub clock: Arc<FakeClock>,
    pub plugins: Arc<FakePlugins>,
    pub slug: WorkspaceSlug,
    pub conv: ConversationId,
}

impl World {
    /// The levels' scope of the world's workspace: what its conversations run on.
    pub fn scope(&self) -> crate::approval_levels::LevelScope {
        crate::approval_levels::LevelScope::Workspace(self.slug.clone())
    }
}

/// The levels' scope of the workspace `dev`, which most worlds seed.
pub(super) fn dev_scope() -> crate::approval_levels::LevelScope {
    crate::approval_levels::LevelScope::Workspace(WorkspaceSlug::parse("dev").unwrap())
}

pub(super) fn config() -> EngineConfig {
    EngineConfig {
        system_prompt: DEFAULT_SYSTEM_PROMPT.into(),
        max_tokens: 1024,
    }
}

pub(super) fn world() -> World {
    let store = Arc::new(MemoryStore::default());
    let provider = Arc::new(ScriptedProvider::default());
    let sink = Arc::new(RecordingSink::default());
    let ids = Arc::new(CountingIds::default());
    let clock = Arc::new(FakeClock::default());
    let plugins = Arc::new(FakePlugins::default());
    let engine = engine_over(&store, &provider, &sink, &ids, &clock, &plugins);
    // Seeded as one already in the database: not created, which would publish and tell the
    // host, so the tests count only what they do.
    let slug = WorkspaceSlug::parse("dev").unwrap();
    let dev = Workspace {
        slug: slug.clone(),
        name: "Dev".into(),
        settings: WorkspaceSettings::default(),
        folder: None,
        avatar: None,
    };
    let seed = ChangeSet {
        workspaces: vec![dev],
        ..Default::default()
    };
    block_on(store.commit(seed)).unwrap();
    let conv = block_on(engine.create_conversation(Some(&slug), &Default::default()))
        .unwrap()
        .id;
    World {
        engine,
        store,
        provider,
        sink,
        ids,
        clock,
        plugins,
        slug,
        conv,
    }
}

/// The levels the worlds' engines read: Papote's, but for the default level, *Only most
/// important*, kept as it was before it became what *Never ask* was (it asked before tools,
/// agents, settings, plugins, pages and hosts), in the template and in `dev`. The tests of the
/// gates and cards run on the default level and need one that asks; the shipped presets are
/// tested apart, each on a store of its own (`MemoryLevels::default()`: Papote's rows).
pub(super) fn asking_default() -> Arc<crate::approval_levels::MemoryLevels> {
    use crate::approval_levels::{LevelScope, LevelStore, MemoryLevels};
    let store = Arc::new(MemoryLevels::default());
    let mut former = crate::permission_items::former::former_presets()
        .into_iter()
        .find(|l| l.id == crate::permission_items::Preset::OnlyMostImportant.id())
        .unwrap();
    // The core tools that change conversations, workspaces and sources are judged now (their
    // gate is tested on the shipped levels, `core_tool_gate`): the tests of what they do run
    // with them allowed.
    for (n, name) in [
        "delete_conversation",
        "edit_conversation",
        "set_conversation_state",
        "reload_plugin_source",
        "create_workspace",
    ]
    .into_iter()
    .enumerate()
    {
        former.rules.insert(
            n,
            crate::permission_items::Rule {
                item: crate::permission_items::Item::parse(&format!("tool:papote.{name}")).unwrap(),
                size: crate::permission_items::SizeCondition::Any,
                state: crate::permission_items::State::Allow,
                once_a_turn: false,
            },
        );
    }
    for scope in [LevelScope::Template, dev_scope()] {
        block_on(store.save_level(&scope, &former)).unwrap();
    }
    store
}

/// [`world`] whose engine reads Papote's own levels as shipped (no edited copy): for the tests
/// of what *Only most important* and *Never ask* do now.
pub(super) fn shipped() -> World {
    let mut w = world();
    let levels = Arc::new(crate::approval_levels::MemoryLevels::default());
    w.engine = w.restarted().with_levels(levels);
    w
}

fn engine_over(
    store: &Arc<MemoryStore>,
    provider: &Arc<ScriptedProvider>,
    sink: &Arc<RecordingSink>,
    ids: &Arc<CountingIds>,
    clock: &Arc<FakeClock>,
    plugins: &Arc<FakePlugins>,
) -> Engine {
    engine_with(store, provider, sink, ids, clock, plugins, config())
}

fn engine_with(
    store: &Arc<MemoryStore>,
    provider: &Arc<ScriptedProvider>,
    sink: &Arc<RecordingSink>,
    ids: &Arc<CountingIds>,
    clock: &Arc<FakeClock>,
    plugins: &Arc<FakePlugins>,
    config: EngineConfig,
) -> Engine {
    Engine::new(
        Ports {
            store: store.clone(),
            providers: Providers::new(provider.clone(), "fake-model").into(),
            plugins: plugins.clone(),
            clock: clock.clone(),
            ids: ids.clone(),
            sink: sink.clone(),
        },
        config,
    )
    .with_levels(asking_default())
    // Its own ids, so the bell never shifts the ids the other tests expect.
    .with_notifications(Arc::new(crate::notification::Notifications::new(
        Arc::new(crate::notification::fake::MemoryNotificationStore::default()),
        sink.clone(),
        clock.clone(),
        Arc::new(CountingIds::default()),
    )))
}

impl World {
    /// [`World::restarted`], its engine configured with `rules` for Papote's rules.
    pub fn restarted_with_rules(&self, rules: &str) -> Engine {
        let config = EngineConfig {
            system_prompt: rules.into(),
            ..config()
        };
        engine_with(
            &self.store,
            &self.provider,
            &self.sink,
            &self.ids,
            &self.clock,
            &self.plugins,
            config,
        )
    }
}
impl World {
    /// A second engine over the same store and ids, as after a restart.
    pub fn restarted(&self) -> Engine {
        engine_over(
            &self.store,
            &self.provider,
            &self.sink,
            &self.ids,
            &self.clock,
            &self.plugins,
        )
    }

    pub fn send(&self, text: &str) -> RunId {
        let run = block_on(self.engine.send(&self.conv, text)).unwrap();
        block_on(self.engine.drive(&run)).unwrap();
        run
    }

    pub fn conversation(&self) -> Conversation {
        block_on(self.store.conversation(&self.conv))
            .unwrap()
            .unwrap()
    }

    pub fn turn(&self, id: &RunId) -> Turn {
        block_on(self.store.turn(id)).unwrap().unwrap()
    }

    pub fn messages(&self) -> Vec<Message> {
        block_on(self.store.messages(&self.conv)).unwrap()
    }

    pub fn cards(&self) -> Vec<Card> {
        block_on(self.store.cards(&self.conv)).unwrap()
    }

    pub fn pending_card(&self) -> Card {
        let pending: Vec<Card> = self
            .cards()
            .into_iter()
            .filter(|c| c.status == Some(CardStatus::Pending))
            .collect();
        assert_eq!(pending.len(), 1, "expected one pending card: {pending:?}");
        pending.into_iter().next().unwrap()
    }

    pub fn topic(&self) -> Topic {
        Topic::Conversation(self.conv.clone())
    }
}

pub(super) fn ask_input() -> Value {
    json!({ "questions": [ {
        "question": "Which database?", "header": "Database",
        "options": [ { "label": "SQLite", "description": "One file" },
                     { "label": "Postgres", "description": "A server" } ] } ] })
}

/// Runs two futures on this thread until both are done, polling `a` first: a turn and the
/// person's action on it (a stop) at the same time.
pub(super) fn both<A: Future, B: Future>(a: A, b: B) -> (A::Output, B::Output) {
    block_on(async {
        let (mut a, mut b) = (pin!(a), pin!(b));
        let (mut ra, mut rb) = (None, None);
        poll_fn(|cx| {
            if ra.is_none()
                && let Poll::Ready(v) = a.as_mut().poll(cx)
            {
                ra = Some(v);
            }
            if rb.is_none()
                && let Poll::Ready(v) = b.as_mut().poll(cx)
            {
                rb = Some(v);
            }
            match (ra.take(), rb.take()) {
                (Some(x), Some(y)) => Poll::Ready((x, y)),
                (x, y) => {
                    (ra, rb) = (x, y);
                    Poll::Pending
                }
            }
        })
        .await
    })
}
