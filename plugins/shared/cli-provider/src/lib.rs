//! What the plugins of a provider whose command-line tool Papote shows (Claude, Codex, Gemini)
//! share on top of `papote-plugin-sdk`. Each reads its tool's state and the status of the
//! provider's services, and has handlers for its views:
//!
//! - [`StatusCache`] and [`StatusPage`] (`status.read { fresh? }`): a status page read over
//!   `wasi:http`, the answer shared between the views; [`statuspage`] parses a Statuspage
//!   `summary.json`.
//! - [`RefreshSetting`] (`settings.read`): `statusRefreshMinutes`.
//! - [`Cli`]: `<program> --version` run through `papote:process`, read into `{ cli }`;
//!   [`KeptCli`] (`cli.inspect`) keeps that answer while the program's state stays the same.
//! - [`Web`] and `component` (WebAssembly only): the network and the clock, and the component's
//!   import of them.
//! - `testing` (feature `testing`): the stand-in network and the scenarios the plugins' tests share.
//!
//! Plain Rust over the SDK: no file, no secret. Never print to stdout from here: `eprintln!` is
//! the component's log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod cli;
pub mod refresh;
pub mod status;
pub mod statuspage;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

#[cfg(test)]
mod tests;

pub use cli::{Cli, KeptCli};
pub use refresh::RefreshSetting;
pub use status::{StatusCache, StatusPage};

/// The one budget of the status page's request, connecting and reading included: under the
/// handler's 15 s.
pub const GET_TOTAL: std::time::Duration = std::time::Duration::from_secs(12);

/// What the plugin asks of the network and the clock: the component's imports, or a test's
/// stand-in.
pub trait Web {
    /// A GET over `wasi:http`: the HTTP status and at most `max` bytes of the body.
    fn get(&mut self, url: &str, max: usize) -> Result<(u16, Vec<u8>), String>;
    /// Milliseconds since the Unix epoch.
    fn now_ms(&mut self) -> u64;
}

/// The component's side, compiled for it only: each plugin's `lib.rs` hands its plugin
/// [`component::Network`].
#[cfg(target_arch = "wasm32")]
pub mod component {
    use super::{GET_TOTAL, Web};
    use papote_plugin_sdk::http::Get;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// The network over `wasi:http` and the system clock.
    pub struct Network;

    impl Web for Network {
        fn get(&mut self, url: &str, max: usize) -> Result<(u16, Vec<u8>), String> {
            Get::new(url)
                .header("accept", "application/json")
                .max_bytes(max)
                .total_timeout(GET_TOTAL)
                .send()
                .map(|r| (r.status, r.body))
        }

        fn now_ms(&mut self) -> u64 {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0)
        }
    }
}
