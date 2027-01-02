//! The integration tests of papote-browser, built as one test binary: each `tests/*.rs` file
//! is a module of it. One binary compiles the shared helpers and links the dependency graph once,
//! where a binary per file did it once per file (minutes on Windows). A new test file must be
//! declared below: papote-guards fails when one is not. One file's tests:
//! `cargo test -p papote-browser --test integration <file>::`.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

mod capture;
mod check;
mod disguise;
mod engine;
mod input;
mod layout;
mod local_network;
mod origin;
mod page_idle;
mod pages;
mod person_wins;
mod record;
mod screencast;
mod screencast_cost;
mod shared_logs;
mod shared_site;
mod tab_theme;
mod tabs;
mod tabs_slow;
mod temp_profile;
mod webrtc;
mod worker_origin;
