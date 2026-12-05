//! The plugin's part of the protocol, on `papote-plugin-sdk`'s [`Plugin`]: the agent's tools,
//! the editor's handlers, and the timer `lsp` that reads the server's notifications while it
//! runs are `papote-plugin-common`'s [`Backend`]. The server is started on first use, and again
//! after it stopped.

use papote_plugin_common::backend::Backend;
pub use papote_plugin_common::backend::TIMER;
use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::Value;

use crate::host::Host;
use crate::server::TypeScriptServer;
use crate::tools;

/// The TypeScript plugin.
pub struct TypeScriptPlugin {
    backend: Backend<TypeScriptServer>,
}

impl TypeScriptPlugin {
    /// The plugin on the runner `host`.
    pub fn new(host: Box<dyn Host>) -> Self {
        Self { backend: Backend::new(host) }
    }
}

impl Plugin for TypeScriptPlugin {
    const NAME: &'static str = "typescript";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SETTINGS: bool = true;

    fn tools(&self) -> Value {
        tools::tools()
    }

    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        self.backend.call_tool(call.name, call.arguments, out).map(|value| ToolResult::json(&value))
    }

    /// Files' editor slots. A file that is not TypeScript or JavaScript gets nothing, and starts
    /// nothing.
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
