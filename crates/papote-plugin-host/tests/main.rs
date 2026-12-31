//! The integration tests of papote-plugin-host, built as one test binary: each `tests/*.rs` file
//! is a module of it. One binary compiles the shared helpers and links the dependency graph once,
//! where a binary per file did it once per file (minutes on Windows). A new test file must be
//! declared below, unless Cargo.toml builds it as a `[[test]]` of its own (host, parallel_starts,
//! slot_calls): papote-guards fails when neither holds. One file's tests:
//! `cargo test -p papote-plugin-host --test integration <file>::`.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod lab;

mod backend_kind;
mod backend_pin;
mod dev_copies;
mod example_plugins;
mod guide;
mod host_capabilities;
mod hostile_catalog;
mod hostile_plugins;
mod idle_stop;
mod lab_fresh;
mod native_background;
mod native_confirm;
mod native_conversations;
mod native_end_meta;
mod native_progress;
mod native_proxy;
mod native_secrets;
mod no_folder;
mod plugin_env;
mod power_ui;
mod process_owners;
mod repository_manifests;
mod required_by;
mod served_slots;
mod shipped_manifests;
mod shipped_program_env;
mod shutdown;
mod slot_lists;
mod store_page;
mod terminal_counts;
mod unusable_kind;
mod working_folder;
mod workspaces;
