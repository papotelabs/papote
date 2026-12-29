//! The integration tests of papote-plugin-runner, built as one test binary: each `tests/*.rs` file
//! is a module of it. One binary compiles the shared helpers and links the dependency graph once,
//! where a binary per file did it once per file (minutes on Windows). A new test file must be
//! declared below: papote-guards fails when one is not. One file's tests:
//! `cargo test -p papote-plugin-runner --test integration <file>::`.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;
mod host_lab;

mod accounts;
mod broker;
mod checks;
mod failures;
mod files;
mod fixture_fresh;
mod handler_limit;
mod host;
mod host_allow;
mod host_broker;
mod host_browser;
mod host_compile;
mod host_run;
mod host_terminal;
mod host_timers;
mod hostile;
mod preopen;
mod process;
mod queued_calls;
mod runner;
mod timers;
