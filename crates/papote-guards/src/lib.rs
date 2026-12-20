//! No code: this crate holds the workspace's architecture checks as tests (`tests/guards.rs`),
//! so `cargo test --workspace` enforces them until a CI host runs `cargo-deny` and a linter.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");
