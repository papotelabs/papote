//! The integration tests of papote-provider-openai-compat, built as one test binary: each `tests/*.rs` file
//! is a module of it. One binary compiles the shared helpers and links the dependency graph once,
//! where a binary per file did it once per file (minutes on Windows). A new test file must be
//! declared below: papote-guards fails when one is not. One file's tests:
//! `cargo test -p papote-provider-openai-compat --test integration <file>::`.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

mod hostile_stream;
mod http;
mod live;
