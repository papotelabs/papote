//! The plugin's part of the protocol, on `papote-plugin-sdk`'s [`Plugin`]: cargo's tools are its
//! own; the agent's rust-analyzer tools, the editor's handlers and the timer `lsp` that reads
//! rust-analyzer's notifications while it runs are `papote-plugin-common`'s [`Backend`].
//! rust-analyzer is started on first use, and again after it stopped.

use papote_plugin_common::backend::Backend;
pub use papote_plugin_common::backend::TIMER;
use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::Value;

use crate::cargo;
use crate::host::Host;
use crate::server::RustAnalyzer;
use crate::tools;

/// The Rust plugin.
pub struct RustPlugin {
    backend: Backend<RustAnalyzer>,
}

impl RustPlugin {
    /// The plugin on the runner `host`.
    pub fn new(host: Box<dyn Host>) -> Self {
        Self { backend: Backend::new(host) }
    }
}

impl Plugin for RustPlugin {
    const NAME: &'static str = "rust";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SETTINGS: bool = true;

    fn tools(&self) -> Value {
        tools::tools()
    }

    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        // cargo's tools never start rust-analyzer.
        if cargo::NAMES.contains(&call.name) {
            return cargo::call(self.backend.host_mut(), call.name, call.arguments).map(|value| ToolResult::json(&value));
        }
        self.backend.call_tool(call.name, call.arguments, out).map(|value| ToolResult::json(&value))
    }

    /// Files' editor slots. A file that is not Rust gets nothing, and starts nothing.
    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        self.backend.handle(method, params, out)
    }

    fn timer(&mut self, id: &str, out: &mut Outbox) {
        self.backend.timer(id, out);
    }

    fn settings(&mut self, values: &Value, _out: &mut Outbox) {
        self.backend.settings(values);
    }
}
