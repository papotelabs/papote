//! What the plugin asks of the world, behind one trait so the tests stand in for all of it:
//! HTTP over `wasi:http` (Ollama's local API, ollama.com's search page, registry.ollama.ai's
//! manifests: the origins the grant names), the core's runs (`run.*`, which start `ollama serve`,
//! `ollama pull` and `ollama rm` as the person), the clock and the plugin's own data folder
//! (`/data`, pre-opened for every plugin).

use serde_json::Value;
use std::time::Duration;

/// An HTTP answer: the status and the body, at most what the request allowed.
pub type Answer = Result<(u16, Vec<u8>), String>;

/// The world as the plugin sees it.
pub trait Host {
    /// A GET of `url` accepting `accept`: at most `max` bytes of the body, within `total`.
    fn get(&mut self, url: &str, accept: &str, max: usize, total: Duration) -> Answer;
    /// A POST of `body` as JSON to `url`, within `total`.
    fn post(&mut self, url: &str, body: &Value, total: Duration) -> Answer;
    /// The core's request `method` (`run.start`, `run.stop`, `run.list`, `run.read`,
    /// `run.forget`) with `params`: its answer, or why it refused, in the core's words.
    fn run(&mut self, method: &str, params: &Value) -> Result<Value, String>;
    /// Milliseconds since the Unix epoch.
    fn now_ms(&mut self) -> u64;
    /// The text of the data file `name`; `None` when there is none.
    fn read_file(&mut self, name: &str) -> Result<Option<String>, String>;
    /// Writes the data file `name` whole, never half; `None` removes it.
    fn write_file(&mut self, name: &str, text: Option<&str>) -> Result<(), String>;
}
