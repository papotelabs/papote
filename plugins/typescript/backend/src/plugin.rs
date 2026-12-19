//! The plugin's part of the protocol, on `papote-plugin-sdk`'s [`Plugin`]: the agent's tools,
//! the editor's handlers and the timer `lsp` are the shared driver's. The server is started on
//! first use, and again after it stopped: idle, or when the TypeScript it runs or its memory
//! changes (both are read at its start only).
//!
//! The Dashboard's Diagnostics panel calls [`PANEL`], answered from what the shared [`Watching`]
//! saw of the server without asking it, and [`START`], which starts it as the `status` tool does;
//! every open view hears [`CHANGED`], with the panel's answer, when that changes.

pub use papote_language_server_plugin::watch::{CHANGED, PANEL, START};
use papote_language_server_plugin::watching::Watching;
use papote_plugin_common::host::Host;
use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::Value;

use crate::server::{NO_SERVER, NO_TYPESCRIPT, TypeScriptServer};
use crate::tools;

/// The settings the server reads at its start only: a change restarts it.
pub const RESTART_ON: &[&str] = &["useProjectTypescript", "tsserverMemory"];

/// The TypeScript plugin.
pub struct TypeScriptPlugin {
    driver: Watching<TypeScriptServer>,
}

impl TypeScriptPlugin {
    /// The plugin on the runner `host`.
    pub fn new(host: Box<dyn Host>) -> Self {
        // The probe's own "not found" is a server that is not installed.
        Self { driver: Watching::new(host, RESTART_ON, &[NO_SERVER, NO_TYPESCRIPT]) }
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
        self.driver.call_tool(call.name, call.arguments, out).map(|value| ToolResult::json(&value))
    }

    /// The Diagnostics panel's handlers, then Files' editor slots. A file that is not TypeScript
    /// or JavaScript gets nothing, and starts nothing.
    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        self.driver.handle(method, params, out)
    }

    fn timer(&mut self, id: &str, out: &mut Outbox) {
        self.driver.timer(id, out);
    }

    fn settings(&mut self, values: &Value, out: &mut Outbox) {
        self.driver.set_settings(values, out);
    }
}
