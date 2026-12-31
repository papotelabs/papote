//! What the plugin asks of the world, behind one trait so the tests stand in for all of it:
//! ComfyUI's local API over `wasi:http` (the one origin the grant names), the core's runs
//! (`run.*`, which start and stop ComfyUI as the person or an agent), the clock, random numbers
//! and the plugin's own data folder (`/data`, pre-opened for every plugin).

use serde_json::Value;
use std::time::Duration;

/// The world as the plugin sees it.
pub trait Host {
    /// A GET: the HTTP status and at most `max` bytes of the body, within `total`.
    fn get(&mut self, url: &str, max: usize, total: Duration) -> Result<(u16, Vec<u8>), String>;
    /// A POST of `body` as JSON: the status and at most `api::MAX_BODY` of the answer, within `total`.
    fn post(&mut self, url: &str, body: &Value, total: Duration) -> Result<(u16, Vec<u8>), String>;
    /// The core's request `method` (`run.start`, `run.stop`, `run.list`, `run.read`, `run.forget`)
    /// with `params`: its answer, or why it refused, in the core's words.
    fn run(&mut self, method: &str, params: &Value) -> Result<Value, String>;
    /// Milliseconds since the Unix epoch.
    fn now_ms(&mut self) -> u64;
    /// Waits `ms` milliseconds: the component's only thread blocks.
    fn sleep_ms(&mut self, ms: u64);
    /// A random 64-bit number.
    fn random(&mut self) -> u64;
    /// The text of the data file `name`; `None` when there is none yet.
    fn read_file(&mut self, name: &str) -> Result<Option<String>, String>;
    /// Writes the data file `name` whole, never half.
    fn write_file(&mut self, name: &str, text: &str) -> Result<(), String>;
}

/// Standard base64 with its `=` padding, as `ui-image` takes it.
pub fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let at = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let n = (at(0) << 16) | (at(1) << 8) | at(2);
        let sextet = |shift: u32| char::from(ABC[((n >> shift) & 63) as usize]);
        out.push(sextet(18));
        out.push(sextet(12));
        out.push(if chunk.len() > 1 { sextet(6) } else { '=' });
        out.push(if chunk.len() > 2 { sextet(0) } else { '=' });
    }
    out
}

/// A UUID v4 in ComfyUI's canonical form (lowercase, hyphenated) from two random numbers: the id
/// the plugin gives each prompt it queues, so it knows its own prompts from anyone else's.
pub fn uuid(high: u64, low: u64) -> String {
    papote_plugin_sdk::ids::uuid_of((u128::from(high) << 64) | u128::from(low))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_pads_as_the_standard_says() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(&[0xff, 0xfe, 0xfd, 0xfc]), "//79/A==");
    }

    #[test]
    fn a_uuid_is_version_4_in_lowercase() {
        let id = uuid(u64::MAX, u64::MAX);
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4");
        assert!(id.chars().all(|c| c == '-' || c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    }
}
