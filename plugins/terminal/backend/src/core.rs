//! What the plugin asks of Papote: the core's `terminal.*` requests (wiki: Terminal plugin, The
//! runner's relay), behind a trait so the tests can stand in for the core.

use serde_json::Value;

/// The version of the core's `terminal.*` family the plugin speaks; every request carries it.
pub const TERMINAL_API: u64 = 1;

/// The core's notification of the number of sessions, `{ "v": 1, "running": n, "ended": n }`,
/// sent after each start of the plugin and on each change.
pub const TERMINAL_SESSIONS_CHANGED: &str = "terminal.sessions_changed";

/// The core's terminals: the runner's `papote:plugin/terminal` import, or a test's stand-in.
pub trait Core {
    /// Sends `method` (`terminal.…`) with `params`, a JSON object as text: the core's answer as
    /// JSON text, or why it refused.
    fn request(&mut self, method: &str, params: &str) -> Result<String, String>;
}

/// Sends `method` with `params` and reads the answer as JSON.
pub fn ask(core: &mut dyn Core, method: &str, params: &Value) -> Result<Value, String> {
    let text = core.request(method, &params.to_string())?;
    serde_json::from_str(&text).map_err(|e| format!("{method}: the core's answer is not JSON: {e}"))
}

/// The runner's `papote:plugin/terminal` import.
#[cfg(target_arch = "wasm32")]
pub struct Runner;

#[cfg(target_arch = "wasm32")]
impl Core for Runner {
    fn request(&mut self, method: &str, params: &str) -> Result<String, String> {
        papote_plugin_sdk::component::terminal::request(method, params)
    }
}
