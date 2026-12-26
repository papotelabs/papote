//! What the providers that run an outside agent CLI per segment share (Claude Code, Codex,
//! Gemini CLI, and the CLIs to come): the loopback MCP endpoint that gives the CLI Papote's tools
//! ([`mcp`], and [`seen`] for the CLIs that send no call id), the registry of the segments
//! running now ([`running`]), the environment a command is given ([`command`]), the reading of
//! a segment's pipes ([`output`]) and its process and memory limits ([`slots`], [`memory`]).
//!
//! Codex and Gemini CLI, which run the same way, share the whole provider: a CLI is a [`Cli`]
//! (its names, models and what it parses) and [`CliProvider`] runs it ([`segment`], [`launch`],
//! [`steps`]).
//!
//! What differs between the CLIs is a parameter: the CLI's name and how a call is matched to
//! its stream ([`mcp::Dialect`]), the variables it may inherit and its default model
//! ([`command`]). The MCP config format and the flags stay in each provider.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod cli;
pub mod command;
pub mod detect;
pub mod guard;
pub mod launch;
pub mod mcp;
pub mod memory;
pub mod models;
pub mod output;
pub mod provider;
pub mod running;
pub mod seen;
pub mod segment;
pub mod shared;
pub mod slots;
pub mod steps;
pub mod stream;

#[cfg(test)]
mod fake;

pub use cli::Cli;
pub use models::{DEFAULT_MODEL, PENDING};
pub use provider::CliProvider;
pub use shared::Config;

/// Locks `m`, taking the data of a poisoned mutex (nothing here is left half-written).
pub fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// `n` random bytes from the OS, as hex; `None` when the OS has none to give.
pub fn random_hex(n: usize) -> Option<String> {
    let mut buf = vec![0u8; n];
    getrandom::fill(&mut buf).ok()?;
    Some(buf.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
