//! The integration tests of papote-server, built as one test binary: each `tests/*.rs` file
//! is a module of it. One binary compiles the shared helpers and links the dependency graph once,
//! where a binary per file did it once per file (minutes on Windows). A new test file must be
//! declared below, unless Cargo.toml builds it as a `[[test]]` of its own (hostile_turns, home_ws):
//! papote-guards fails when neither holds. One file's tests:
//! `cargo test -p papote-server --test integration <file>::`.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

mod accounts_flag_ws;
mod accounts_ws;
mod activity_store_ws;
mod activity_ws;
mod added_plugins_ws;
mod agent_defaults_ws;
mod agents_ws;
mod attachment_files_ws;
mod attachments_ws;
mod auto_title_ws;
mod auto_update_ws;
mod automation_ws;
mod background_ws;
mod builtin_source_ws;
mod choose_ws;
mod command_process;
mod command_ws;
mod core_tools_ws;
mod create_workspace_ws;
mod end_ws;
mod experimental_ws;
mod export_ws;
mod feedback_ws;
mod folder_setting_ws;
mod fs_watch_ws;
mod fs_ws;
mod global_settings_ws;
mod hostile_auth;
mod hostile_install_ws;
mod hostile_learn_ws;
mod hostile_network_path_ws;
mod hostile_plugins_ws;
mod hostile_rpc;
mod hostile_screencast_ws;
mod hostile_source_repo_ws;
mod hostile_sources_ws;
mod install_ws;
mod installed_ws;
mod keys_ws;
mod levels_ws;
mod lifecycle_ws;
mod links_ws;
mod local_sources_ws;
mod mcp_links_ws;
mod mcp_servers_flag_ws;
mod notifications_ws;
mod plugin_asks_ws;
mod plugin_gate_ws;
mod plugin_life_ws;
mod plugin_permissions_ws;
mod plugin_progress_ws;
mod plugin_reload_ws;
mod plugin_revoke_ws;
mod plugin_settings_ws;
mod plugin_start_ws;
mod plugins_ws;
mod prepared_review_ws;
mod prepared_ws;
mod prompt_text_ws;
mod providers_ws;
mod pty_input_ws;
mod pty_order_ws;
mod pty_release_ws;
mod pty_window_ws;
mod pty_ws;
mod queue_ws;
mod remote_list_ws;
mod screencast_ws;
mod secret_settings_ws;
mod secrets_ws;
mod security_settings_ws;
mod send_message_ws;
mod shutdown_ws;
mod slot_runs_ws;
mod source_add_ws;
mod source_check_ws;
mod source_install_ws;
mod sources_ws;
mod store_page_ws;
mod tiers_ws;
mod updates_ws;
mod view_release_ws;
mod view_state_ws;
mod window_console_ws;
mod workspaces_ws;
mod ws;
