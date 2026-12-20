//! The plugin's part of the protocol, on `papote-plugin-sdk`'s [`Plugin`]: cargo's tools are its
//! own; the agent's rust-analyzer tools, the editor's handlers and the timer `lsp` are the shared
//! driver's. rust-analyzer is started on first use, and again after it stopped: idle, or when
//! the trust in the project's build scripts changes (what is checked before a start, and the
//! variables of its runs, depend on it).
//!
//! The Dashboard's Diagnostics panel calls [`PANEL`], answered from what the shared [`Watching`]
//! saw of rust-analyzer without asking it, and [`START`], which starts it as the `status` tool
//! does; every open view hears [`CHANGED`], with the panel's answer, when that changes.

pub use papote_language_server_plugin::watch::{CHANGED, PANEL, START};
use papote_language_server_plugin::watching::Watching;
use papote_plugin_common::host::Host;
use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::Value;

use crate::cargo::{self, Cargo};
use crate::server::RustAnalyzer;
use crate::tools;

/// The settings rust-analyzer is started with: a change restarts it.
pub const RESTART_ON: &[&str] = &["trustBuildScripts"];

/// The Rust plugin.
pub struct RustPlugin {
    driver: Watching<RustAnalyzer>,
    cargo: Cargo,
}

impl RustPlugin {
    /// The plugin on the runner `host`.
    pub fn new(host: Box<dyn Host>) -> Self {
        // A missing rust-analyzer is a program not found: no reason of its own says so.
        Self { driver: Watching::new(host, RESTART_ON, &[]), cargo: Cargo::default() }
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
            return self.cargo.call(self.driver.host_mut(), call.name, call.arguments, call.meta).map(|value| ToolResult::json(&value));
        }
        self.driver.call_tool(call.name, call.arguments, out).map(|value| ToolResult::json(&value))
    }

    /// The Diagnostics panel's handlers, then Files' editor slots. A file that is not Rust gets
    /// nothing, and starts nothing.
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
