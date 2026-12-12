//! What the plugin asks of Papote: the core's `run.*` requests (wiki: Runner plugin, Where the
//! processes live), behind a trait so the tests can stand in for the core. The core takes the
//! owner from the call the plugin serves (an agent's tool call, or the tab marked
//! `actsForPerson`); the plugin never names it.

use serde_json::Value;

/// The version of the core's `run.*` family the plugin speaks; every request carries it.
pub const RUN_API: u64 = 1;

/// The core's runs: the runner's `papote:plugin/run` import, or a test's stand-in.
pub trait Core {
    /// Sends `method` (`run.…`) with `params`, a JSON object as text: the core's answer as JSON
    /// text, or why it refused (a sentence for the person).
    fn request(&mut self, method: &str, params: &str) -> Result<String, String>;
}

/// Sends `method` with `params` and reads the answer as JSON.
pub fn ask(core: &mut dyn Core, method: &str, params: &Value) -> Result<Value, String> {
    let text = core.request(method, &params.to_string())?;
    serde_json::from_str(&text).map_err(|e| format!("{method}: the core's answer is not JSON: {e}"))
}

/// The runner's `papote:plugin/run` import.
#[cfg(target_arch = "wasm32")]
pub struct Runner;

#[cfg(target_arch = "wasm32")]
impl Core for Runner {
    fn request(&mut self, method: &str, params: &str) -> Result<String, String> {
        papote_plugin_sdk::component::run::request(method, params)
    }
}

/// Time for a tool that waits: the real clock in the component, a test's stand-in natively.
pub trait Clock {
    /// Time since some fixed start.
    fn now(&self) -> std::time::Duration;
    /// Waits `d`: the component's only thread blocks, as WASI's monotonic clock serves it.
    fn sleep(&mut self, d: std::time::Duration);
}

/// `std::time` and `std::thread::sleep`.
pub struct RealClock(std::time::Instant);

impl Default for RealClock {
    fn default() -> RealClock {
        RealClock(std::time::Instant::now())
    }
}

impl Clock for RealClock {
    fn now(&self) -> std::time::Duration {
        self.0.elapsed()
    }

    fn sleep(&mut self, d: std::time::Duration) {
        std::thread::sleep(d);
    }
}

/// The wall clock in milliseconds since the epoch, as runs and records are stamped.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}
