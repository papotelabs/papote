//! What the providers that run an outside agent CLI per segment share (Claude Code, Gemini CLI,
//! and the CLIs to come): the loopback MCP endpoint that gives the CLI Papote's tools
//! ([`mcp`], and [`seen`] for the CLIs that send no call id), the registry of the segments
//! running now ([`running`]), the environment a command is given ([`command`]), the reading of
//! a segment's pipes ([`output`]) and its process and memory limits ([`slots`], [`memory`]).
//!
//! What differs between the CLIs is a parameter: the CLI's name and how a call is matched to
//! its stream ([`mcp::Dialect`]), the variables it may inherit and its default model
//! ([`command`]). The MCP config format and the flags stay in each provider.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod command;
pub mod guard;
pub mod mcp;
pub mod memory;
pub mod output;
pub mod running;
pub mod seen;
pub mod slots;

/// Locks `m`, taking the data of a poisoned mutex (nothing here is left half-written).
pub fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}
