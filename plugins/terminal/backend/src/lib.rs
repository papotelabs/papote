//! The Terminal plugin's backend (wiki: Terminal plugin, build step 16): a thin WebAssembly
//! component on `papote-plugin-sdk`. The sessions, the shells, the screen and the access rules
//! are the core's (`papote-terminal`, the `terminal.*` family, Decision 1); the plugin forwards the
//! Terminal tab's calls to it, gives agents their tools ([`tools`]), keeps the tab layout and the person's custom profiles in its data
//! folder and feeds the status item.
//! Its grant is `permissions: ["capability:terminal", "capability:terminal.person"]`; no file root, program or
//! network of its own (the data folder is every plugin's).
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is
//! compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod core;
pub mod custom;
pub mod layout;
pub mod look;
pub mod menu;
pub mod plugin;
pub mod status;
pub mod tools;
pub mod versioned;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_agent;
#[cfg(test)]
mod tests_custom;
#[cfg(test)]
mod tests_layout;
#[cfg(test)]
mod tests_look;
#[cfg(test)]
mod tests_restore;
#[cfg(test)]
mod tests_tools;

use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use plugin::Terminal;
use serde_json::Value;

/// The data folder's name inside the component.
pub const DATA: &str = "/data";

impl Plugin for Terminal {
    const NAME: &'static str = "terminal";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SETTINGS: bool = true;

    fn tools(&self) -> Value {
        tools::listed()
    }

    fn call_tool(&mut self, call: ToolCall<'_>, _out: &mut Outbox) -> Result<ToolResult, String> {
        Ok(self.tool(call.name, call.arguments))
    }

    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        Terminal::handle(self, method, params, out)
    }

    fn notification(&mut self, method: &str, params: &Value, out: &mut Outbox) {
        Terminal::notification(self, method, params, out);
    }

    fn settings(&mut self, values: &Value, out: &mut Outbox) {
        Terminal::settings(self, values, out);
    }
}

#[cfg(target_arch = "wasm32")]
papote_plugin_sdk::export_plugin!(Terminal => Terminal::new(Box::new(core::Runner), DATA));
