//! The plugin's part of the protocol, on `papote-plugin-sdk`'s [`Plugin`]: the agent's tools,
//! the editor's handlers and the timer `lsp` are the shared [`Driver`]'s. The server is started
//! on first use, and again after it stopped: idle, or when the TypeScript it runs or its memory
//! changes (both are read at its start only).
//!
//! The Dashboard's Diagnostics panel calls [`PANEL`], answered from what the [`Watch`] saw of
//! the server without asking it, and [`START`], which starts it as the `status` tool does; every
//! open view hears [`CHANGED`], with the panel's answer, when that changes.

use std::time::Instant;

use papote_language_server_plugin::driver::Driver;
use papote_plugin_common::host::Host;
use papote_plugin_common::server::Server;
use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};

use crate::server::{NO_SERVER, NO_TYPESCRIPT, TypeScriptServer};
use crate::tools;
use crate::watch::Watch;

/// The settings the server reads at its start only: a change restarts it.
pub const RESTART_ON: &[&str] = &["useProjectTypescript", "tsserverMemory"];
/// The panel's read: the server's state, its counts and first problems.
pub const PANEL: &str = "diagnosticsPanel";
/// The panel's Start: starts the server when it does not run, then answers as [`PANEL`].
pub const START: &str = "startServer";
/// The event the views hear when the panel's answer changed; its data is that answer.
pub const CHANGED: &str = "diagnostics.changed";

/// The TypeScript plugin.
pub struct TypeScriptPlugin {
    driver: Driver<TypeScriptServer>,
    watch: Watch,
}

impl TypeScriptPlugin {
    /// The plugin on the runner `host`.
    pub fn new(host: Box<dyn Host>) -> Self {
        let (host, watch) = Watch::host(host, TypeScriptServer::SERVER_STATUS);
        Self { driver: Driver::new(Box::new(host), RESTART_ON), watch }
    }

    /// What the Diagnostics panel shows.
    fn panel(&self) -> Value {
        self.watch.panel(TypeScriptServer::NAME, TypeScriptServer::BUSY)
    }

    /// Tells the views the panel's answer when it changed.
    fn tell(&self, out: &mut Outbox) {
        if self.watch.should_tell(Instant::now()) {
            out.event(CHANGED, self.panel());
        }
    }

    /// Notes what a call that may have started the server answered: the probe's own "not found"
    /// is a server that is not installed.
    fn after_call<T>(&self, answer: &Result<T, String>) {
        if let Err(reason) = answer
            && (reason == NO_SERVER || reason == NO_TYPESCRIPT)
        {
            self.watch.note_missing();
        }
        self.watch.after_call(answer);
    }

    /// Starts the server unless it runs, as the `status` tool does.
    fn start(&mut self, out: &mut Outbox) -> Value {
        if !self.watch.running() {
            self.watch.before_call();
            let answer = self.driver.call_tool("status", &json!({}), out);
            self.after_call(&answer);
        }
        self.tell(out);
        self.panel()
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
        self.watch.before_call();
        let answer = self.driver.call_tool(call.name, call.arguments, out);
        self.after_call(&answer);
        self.tell(out);
        answer.map(|value| ToolResult::json(&value))
    }

    /// The Diagnostics panel's handlers, then Files' editor slots. A file that is not TypeScript
    /// or JavaScript gets nothing, and starts nothing.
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
            self.after_call::<()>(&Err(error.message.clone()));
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
