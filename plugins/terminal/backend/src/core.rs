//! What the plugin asks of Papote: the core's `terminal.*` requests (wiki: Terminal plugin, The
//! runner's relay), behind a trait so the tests can stand in for the core.

/// The core's terminals (`terminal.…` requests), behind the trait the Runner plugin shares.
pub use papote_plugin_support::core_request::{Core, ask};

/// The version of the core's `terminal.*` family the plugin speaks; every request carries it.
pub const TERMINAL_API: u64 = 1;

/// The core's notification of the number of sessions, `{ "v": 1, "running": n, "ended": n }`,
/// sent after each start of the plugin and on each change.
pub const TERMINAL_SESSIONS_CHANGED: &str = "terminal.sessions_changed";

/// The runner's `papote:plugin/terminal` import.
#[cfg(target_arch = "wasm32")]
pub struct Runner;

#[cfg(target_arch = "wasm32")]
impl Core for Runner {
    fn request(&mut self, method: &str, params: &str) -> Result<String, String> {
        papote_plugin_sdk::component::terminal::request(method, params)
    }
}
