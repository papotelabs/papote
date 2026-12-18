//! The plugin's part of the protocol, on `papote-plugin-sdk`'s [`Plugin`]: cargo's tools are its
//! own; the agent's rust-analyzer tools, the editor's handlers and the timer `lsp` are the shared
//! [`Driver`]'s. rust-analyzer is started on first use, and again after it stopped: idle, or when
//! the trust in the project's build scripts changes (what is checked before a start, and the
//! variables of its runs, depend on it).
//!
//! The Dashboard's Diagnostics panel calls [`PANEL`], answered from what the [`Watch`] saw of
//! rust-analyzer without asking it, and [`START`], which starts it as the `status` tool does;
//! every open view hears [`CHANGED`], with the panel's answer, when that changes.

use std::time::Instant;

use papote_language_server_plugin::driver::Driver;
use papote_plugin_common::host::Host;
use papote_plugin_common::server::Server;
use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};

use crate::cargo::{self, Cargo};
use crate::server::RustAnalyzer;
use crate::tools;
use crate::watch::Watch;

/// The settings rust-analyzer is started with: a change restarts it.
pub const RESTART_ON: &[&str] = &["trustBuildScripts"];
/// The panel's read: the server's state, its counts and first problems.
pub const PANEL: &str = "diagnosticsPanel";
/// The panel's Start: starts the server when it does not run, then answers as [`PANEL`].
pub const START: &str = "startServer";
/// The event the views hear when the panel's answer changed; its data is that answer.
pub const CHANGED: &str = "diagnostics.changed";

/// The Rust plugin.
pub struct RustPlugin {
    driver: Driver<RustAnalyzer>,
    cargo: Cargo,
    watch: Watch,
}

impl RustPlugin {
    /// The plugin on the runner `host`.
    pub fn new(host: Box<dyn Host>) -> Self {
        let (host, watch) = Watch::host(host, RustAnalyzer::SERVER_STATUS);
        Self { driver: Driver::new(Box::new(host), RESTART_ON), cargo: Cargo::default(), watch }
    }

    /// What the Diagnostics panel shows.
    fn panel(&self) -> Value {
        self.watch.panel(RustAnalyzer::NAME, RustAnalyzer::BUSY)
    }

    /// Tells the views the panel's answer when it changed.
    fn tell(&self, out: &mut Outbox) {
        if self.watch.should_tell(Instant::now()) {
            out.event(CHANGED, self.panel());
        }
    }

    /// Starts rust-analyzer unless it runs, as the `status` tool does.
    fn start(&mut self, out: &mut Outbox) -> Value {
        if !self.watch.running() {
            self.watch.before_call();
            let answer = self.driver.call_tool("status", &json!({}), out);
            self.watch.after_call(&answer);
        }
        self.tell(out);
        self.panel()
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
        self.watch.before_call();
        let answer = self.driver.call_tool(call.name, call.arguments, out);
        self.watch.after_call(&answer);
        self.tell(out);
        answer.map(|value| ToolResult::json(&value))
    }

    /// The Diagnostics panel's handlers, then Files' editor slots. A file that is not Rust gets
    /// nothing, and starts nothing.
    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        match method {
            PANEL => return Ok(self.panel()),
            START => return Ok(self.start(out)),
            _ => {}
        }
        self.watch.before_call();
        let answer = self.driver.handle(method, params, out);
        // Only a handler's own failure can be a start's: not an unknown method or bad arguments.
        if let Err(error) = &answer
            && error.code == RpcError::failed("").code
        {
            self.watch.after_call::<()>(&Err(error.message.clone()));
        }
        self.tell(out);
        answer
    }

    fn timer(&mut self, id: &str, out: &mut Outbox) {
        self.driver.timer(id, out);
        self.tell(out);
    }

    fn settings(&mut self, values: &Value, out: &mut Outbox) {
        self.driver.set_settings(values, out);
        self.tell(out);
    }
}
