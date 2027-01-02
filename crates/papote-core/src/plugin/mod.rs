//! Plugins as the core sees them: the manifest, name rules, the MCP results, the
//! `workspace/<slug>/plugins` topic, the events a backend sends its views, the plugins added to
//! each workspace ([`added`]), the [`PluginHost`] port every plugin call goes through, and the
//! [`gateway::PluginGateway`] the server calls.
//!
//! The host itself (finding plugins, starting processes, stdio) does IO and lives in the
//! `papote-plugin-host` crate.

pub mod accounts;
pub mod activity;
pub mod activity_event;
pub mod activity_kinds;
pub mod activity_log;
pub mod activity_model;
pub mod activity_store;
pub mod added;
pub mod anthropic_status;
pub mod auto_update;
pub mod browser;
pub mod call_desk;
pub mod claude_status;
pub mod confirm_ask;
pub mod contribute;
pub mod conversation_list;
mod conversation_ref;
pub mod conversation_tags;
pub mod details;
pub mod end_link;
pub mod event;
pub mod folder_sources;
pub mod gateway;
pub mod grant_accounts;
pub mod grant_desk;
pub mod grant_items;
pub mod grant_log;
pub mod grant_place;
pub mod granted_roots;
pub mod handler_limit;
pub mod handler_progress;
pub mod hold_desk;
pub mod host;
pub mod host_pattern;
pub mod in_force;
pub mod install;
pub mod install_package;
pub mod install_plan;
mod install_powers;
pub mod keys;
pub mod large;
pub mod lent_slots;
pub(crate) mod link_route;
pub mod links;
pub mod links_changed;
pub mod live_grant;
pub mod local_folder;
pub mod loopback;
pub mod manifest;
pub mod manifest_instructions;
pub mod mark;
pub mod mcp;
pub mod missing_program;
pub mod names;
pub mod network;
pub mod new_asks;
mod no_plugins;
pub mod offer;
pub mod offers;
pub mod permissions;
pub mod permissions_view;
pub mod plugin_asks;
pub mod plugin_notice;
pub mod plugin_start;
pub mod plugin_text;
pub mod power_frames;
pub mod power_page;
pub mod power_ui;
pub mod prepared;
pub mod program_check;
pub mod program_env;
pub mod provider_detect;
pub mod provider_status;
pub mod refusal;
pub mod refused;
pub mod refused_desk;
pub mod refused_notice;
pub mod reload;
pub mod remote;
pub mod request_view;
pub mod revoke;
pub(crate) mod root_paths;
pub mod run;
pub mod sandbox;
mod sandbox_roots;
pub mod secrets;
pub mod semver;
pub mod settings;
pub mod slot_call;
pub mod slot_list;
pub mod slot_plan;
pub mod slot_route;
pub mod slot_view;
pub mod slots;
pub mod source_install;
pub mod sources;
pub mod sources_check;
pub mod sources_edit;
pub mod sources_view;
pub mod store_page;
pub mod tab_places;
pub mod terminal;
pub mod unusable;
pub mod updates;
pub mod usage;
pub mod view;
pub mod view_ref;
pub mod view_state;
pub mod when;
pub mod working_folder;
pub mod working_folder_end;
pub mod working_folder_runs;

#[cfg(any(test, feature = "fakes"))]
pub mod activity_fake;
#[cfg(any(test, feature = "fakes"))]
pub mod fake;
#[cfg(any(test, feature = "fakes"))]
mod fake_callers;
#[cfg(any(test, feature = "fakes"))]
pub mod fake_one_at_a_time;
#[cfg(any(test, feature = "fakes"))]
pub mod fake_settings;
#[cfg(any(test, feature = "fakes"))]
pub mod fake_workspace_files;

#[cfg(test)]
mod added_tests;
#[cfg(test)]
mod contribute_tests;
#[cfg(test)]
mod contribute_tests_widgets;
#[cfg(test)]
mod details_tests;
#[cfg(test)]
mod granted_roots_tests;
#[cfg(test)]
mod host_manifest_tests;
#[cfg(test)]
mod manifest_permission_tests;
#[cfg(test)]
mod manifest_tests;
#[cfg(test)]
mod prepared_places_tests;
#[cfg(test)]
mod prepared_tests;
#[cfg(test)]
mod refusal_tests;
#[cfg(test)]
mod sandbox_app_data_tests;
#[cfg(test)]
mod sandbox_paths_tests;
#[cfg(test)]
mod sandbox_tests;
#[cfg(test)]
mod store_page_tests;
#[cfg(test)]
mod unusable_tests;

mod error;
mod host_port;
pub use conversation_ref::ConversationRef;
use error::unknown;
pub use error::{Asset, PluginError};
pub use host_port::PluginHost;
pub use no_plugins::NoPlugins;
