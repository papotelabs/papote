//! The plugin host (wiki: Plugin runtime, Plugin system design).
//!
//! - **Finding plugins:** [`Catalog::load`] reads `<dir>/<plugin>/plugin.json` under each
//!   plugin folder given (in development the repository's `plugins/`); [`Catalog::load_with`]
//!   adds the installed plugins of an [`InstalledStore`] (`<app data>/plugins/`), a local
//!   plugin of the same id shadowing an installed one.
//! - **Installing:** [`installed`] plans, applies, undoes and removes installs of unpacked
//!   packages into `<app data>/plugins/<id>/<version>/`, recorded in `installed.json`.
//! - **Per workspace:** a plugin found does nothing in a workspace until it is added there
//!   (the core tells the host which, from the store); removing it stops its process there.
//! - **Processes:** one per plugin per workspace, started on demand (a tool, a handler, a
//!   status item on screen) through `papote-process`, from a dev copy of the files it runs
//!   under the app data folder when the host has one ([`devcopy`]), else in the plugin's
//!   folder, with
//!   `PAPOTE_WORKSPACE` and `PAPOTE_PLUGIN` set, in an otherwise empty environment but for the
//!   allow-list in `native_env.rs`.
//!   A `backend.kind: "wasm"` plugin's process is `papote-plugin-runner` ([`sandbox`]), given
//!   on its first stdin line the start configuration computed from the plugin's recorded grant
//!   in that workspace, `${workspace}` being the workspace's folder ([`folder`]); a native
//!   plugin runs its own argv, with no sandbox. Each start of a runner is issued a credential
//!   of the core proxy for the programs it runs, and each start of a native plugin one for
//!   itself, given in `HTTPS_PROXY`, `HTTP_PROXY` and `ALL_PROXY` (advisory) and withdrawn when
//!   the process stops or the plugin is removed ([`Sandbox::proxy`]); a runner's `secret.read`
//!   requests are answered from [`Sandbox::secrets`] and its `activity` reports logged and
//!   handed to the sink; a native plugin's own `secret.read` is answered by the same rules and
//!   each read logged by the host ([`requests_secret`]). A running process is sent
//!   `secret.changed` when one of its declared secrets is set or cleared ([`secret_changed`]).
//!   A process idle for the workspace's delay is stopped
//!   ([`lifecycle`]: the rule), unless `backend.keepAlive`; it starts again on its next call.
//! - **Protocol:** JSON-RPC 2.0, one message per line on stdio. MCP `initialize`, then
//!   `notifications/initialized`, `tools/list` and `tools/call`; handlers are plain methods
//!   (status: `{ workspace, id }` → `{ text, icon?, tone?, tooltip?, link? }`); the plugin
//!   pushes status values with the `status.changed` notification and tells its views something
//!   with `view.event` `{ name, data }` (relayed as the server's `plugin.event`). A tool call
//!   the engine drops (the person stopped the turn) gets `notifications/cancelled`.
//! - **Slots a plugin offers:** its process asks `slot.call` (a data slot's contributors called,
//!   [`slot_calls`]) and `slot.list` (a view slot's contributions listed, [`slot_lists`]), as
//!   the slot's owner only; the owner is sent `slot.changed` when a view slot's list may have
//!   changed.
//! - **Automations:** a runner's `automation.*` is answered by the core's automations for a
//!   plugin granted `automation` ([`Host::set_automations`]); the core sends the plugin
//!   `automation.finished` and `automation.changed` through the host.
//! - **Starts:** a step's tool list starts the idle plugins in parallel under one timeout and
//!   waits only for those whose list is unknown; each list is kept across restarts.
//! - **Failures:** a plugin that cannot start, or exits on its own, is marked failed with its
//!   exit and the end of its stderr; the rest runs on. `restart` tries again.
//! - **Settings:** each plugin's settings file in the workspace folder, read, resolved and
//!   written by the core's rules, watched, given in `initialize`, `settings.changed` and
//!   `settings.get`, and served in the view ([`settings`]).
//! - **Programs:** granted program names are found on the `PATH` when a plugin is added and by
//!   **Detect again** ([`papote_core::plugin::PluginHost::locate_programs`]), their
//!   `--version` read ([`versions`]); the grant records the paths and the checks.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod account_changed;
mod added;
mod api;
mod assets;
mod automation_backend;
mod background;
mod callers;
mod calls;
pub mod catalog;
mod client;
mod client_progress;
mod client_read;
mod compile;
mod devcopy;
mod files;
mod folder;
mod held_back;
mod host;
pub mod installed;
mod installed_swap;
mod lent;
mod lifecycle;
mod local_folders;
mod named_files;
mod native_env;
mod notify_person;
mod per_plugin;
pub mod process_owners;
mod push_rate;
mod reload;
mod requests;
mod requests_account;
mod requests_account_ensure;
mod requests_automation;
mod requests_browser;
mod requests_browser_access;
mod requests_browser_check;
mod requests_browser_home;
mod requests_browser_record;
mod requests_browser_save;
mod requests_browser_tabs;
mod requests_confirm;
mod requests_conversation;
mod requests_conversation_meta;
mod requests_event;
mod requests_grant;
mod requests_provider;
mod requests_run;
mod requests_run_reason;
mod requests_run_start;
mod requests_secret;
mod requests_terminal;
mod requests_terminal_control;
mod requests_terminal_create;
mod requests_terminal_custom;
mod requests_terminal_io;
mod roots;
mod rpc_codes;
pub mod run_link;
pub mod sandbox;
mod secret_changed;
mod settings;
mod settings_file;
mod settings_watch;
mod settle;
mod shutdown;
mod slot_calls;
mod slot_lists;
pub mod sources;
mod start;
mod start_pin;
mod start_spec;
mod status;
mod stderr;
mod terminal_counts;
mod terminal_holds;
mod terminal_keys;
pub mod terminal_link;
mod terminal_shape;
pub mod terminal_titles;
mod tool_pages;
mod versioned_params;
mod versions;
mod workspace_facts;
mod workspace_files;
mod workspace_meta;
mod workspace_target;

pub use api::MAX_VIEW;
pub use assets::{MAX_IMAGE, MAX_SVG};
pub use catalog::{Catalog, Entry, Loading};
pub use host::{Host, Timeouts};
pub use installed::InstalledStore;
pub use process_owners::{ProcessOwnersNow, snapshot_of};
pub use run_link::{RunLink, RunTables};
pub use sandbox::{BrowserLink, ClaudeSource, ProviderSource, Sandbox, Secrets, runner_beside};
pub use sources::SourcesStore;
pub use status::STATUS_CHANGED;
pub use terminal_link::{TerminalLink, Terminals};
pub use terminal_titles::{ConversationTitles, StoreTitles};
