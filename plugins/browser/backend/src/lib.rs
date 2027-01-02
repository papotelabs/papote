//! The Browser plugin's backend (wiki: Browser plugin, piece 8): the agent's eighteen browser tools,
//! each one request of the core's `browser.*` family sent through the SDK's `browser` import; the
//! Browser tab's calls (`page.*`); the URL check panel's (`url.*`, check.rs); and the `browser:`
//! links' resolver (links.rs). The engine, the
//! pages, the origin rules and the screenshots' files are the core's (decision 11); the plugin
//! names the tools and shapes their results. A WebAssembly component of the `papote:plugin@0.1.0`
//! world, built on `papote-plugin-sdk`, which speaks the protocol. No file, no program, no network
//! of its own; its two grants are `capability:browser` (the agents' pages) and
//! `capability:browser.person` (the person's page, for the tab, which is `actsForPerson`).
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is
//! compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod check;
pub mod conversations;
pub mod links;
pub mod marked;
pub mod plugin;
pub mod tabs;
pub mod tools;

#[cfg(test)]
mod tests;

use papote_plugin_sdk::{Outbox, Plugin, Relay, RpcError, ToolCall, ToolResult};
use plugin::Browser;
use serde_json::Value;

impl Plugin for Browser {
    const NAME: &'static str = "browser";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SETTINGS: bool = true;

    fn tools(&self) -> Value {
        tools::listed()
    }

    fn call_tool(&mut self, call: ToolCall<'_>, _out: &mut Outbox) -> Result<ToolResult, String> {
        Ok(self.run(call.name, call.arguments))
    }

    fn settings(&mut self, values: &Value, _out: &mut Outbox) {
        self.take_settings(values);
    }

    /// The Browser tab's calls the runner answers beside the component (tabs.rs).
    fn relays(&self) -> Vec<Relay> {
        tabs::relays()
    }

    /// The Browser tab's calls (piece 12), made by a view marked `actsForPerson`: Papote acts on
    /// the person's page for them, and refuses them from any other view (decision 16).
    fn handle(&mut self, method: &str, params: &Value, _out: &mut Outbox) -> Result<Value, RpcError> {
        if method == "resolveLink" {
            // The `browser:` links (piece 14): no page is touched, so no grant is needed.
            return Ok(links::resolve(params));
        }
        // The URL check panel (check.rs): any view of the plugin; the core checks the grant.
        match method {
            "url.check" => self.check(params),
            "url.thumbnail" => self.thumbnail(params),
            _ => self.view_call(method, params),
        }
    }
}

#[cfg(target_arch = "wasm32")]
papote_plugin_sdk::export_plugin!(Browser => Browser::new());
