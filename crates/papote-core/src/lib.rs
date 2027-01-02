//! Papote's core: the domain, the agent loop (the Engine) and the ports it talks through.
//!
//! No IO here. Storage ([`store::Store`]), model providers ([`provider::Provider`] and its three
//! layers), time ([`time::Clock`]), ids ([`ids::IdGen`]) and publishing ([`view::EventSink`]) are
//! traits, implemented by adapter crates and faked in tests (feature `fakes`); so are plugins
//! ([`plugin::PluginHost`]).

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod accounts;
pub mod add_plugin_source;
pub mod agent_default;
pub mod agent_defaults_plan;
pub mod agent_defaults_tool;
pub mod agent_file;
pub mod agents;
pub mod agents_tool;
pub mod approval_levels;
pub mod ask;
pub mod attachment;
pub mod automation;
pub mod background;
pub mod boot;
pub mod call_agent;
pub mod card;
pub mod card_answer;
pub mod card_text;
pub mod choice;
pub mod choice_switch;
pub mod claude_limits;
pub mod command;
pub mod conditions;
pub mod confirm;
pub mod conflict;
pub mod conversation;
pub mod conversation_level_tool;
pub mod conversation_meta;
pub mod conversation_search;
pub mod conversation_tools;
pub mod create_workspace;
pub(crate) mod defuse;
pub mod delete_conversation;
pub mod delete_workspace;
pub mod edit_conversation;
pub mod engine;
pub mod experimental;
pub mod export;
pub mod feedback;
pub mod find_place;
pub mod find_place_plugins;
pub mod general;
pub mod global_settings;
pub mod global_settings_plan;
pub mod global_settings_tool;
pub mod history;
pub mod housekeeping;
pub mod ids;
pub mod instructions;
pub mod keymap;
pub mod learn;
pub mod level_change;
pub mod link;
pub mod link_mcp;
pub mod list_conversations;
pub mod message;
pub mod not_found;
pub mod notification;
pub mod notify;
pub mod oauth;
pub mod outside;
pub mod permission_items;
pub mod permission_outcome;
pub mod permission_text;
pub mod permission_tools;
pub mod places;
pub mod plugin;
pub mod prepared_run;
pub mod prepared_template;
pub mod prepared_tools;
pub(crate) mod present;
pub mod presets;
pub mod process_owners;
pub mod prompt_sources;
pub mod prompt_texts;
pub mod propose;
pub mod provider;
pub mod provider_list;
pub mod provider_pick;
pub mod providers;
pub mod push;
pub mod read_activity;
pub mod release_repositories;
pub mod request_restart;
pub mod request_tool;
pub mod restart_plugin;
pub mod search_plugins;
pub mod secret_conversations;
pub mod secret_store;
pub mod secret_text;
pub mod security_settings;
pub mod security_settings_card;
pub mod security_settings_effects;
mod security_settings_parse;
pub mod security_settings_plan;
mod security_settings_probes;
mod security_settings_reach;
pub mod security_settings_read;
pub mod security_settings_tool;
pub mod send_message;
pub mod send_message_wait;
pub mod set_conversation_state;
pub mod settings_tool;
pub mod show_file;
pub mod show_link;
pub mod show_secret;
pub mod slot_wait;
pub mod slug;
pub mod start_tools;
pub mod store;
pub(crate) mod text_file;
pub mod tiers;
pub mod time;
pub mod title_marks;
pub mod tool_bound;
pub mod tool_gate;
pub mod tools;
pub mod turn_ended;
pub mod view;
pub mod window_console;
pub mod window_console_tool;
pub mod workspace_avatar;
pub mod workspace_entry;

#[cfg(any(test, feature = "fakes"))]
pub mod fakes;

/// Version of the API between the shell and the backend; `hello` compares it.
pub const API_VERSION: u32 = 1;
