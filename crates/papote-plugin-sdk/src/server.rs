//! The dispatcher: one JSON-RPC message in, its answer out. It answers MCP's handshake and
//! `tools/list`, reads `tools/call`, follows the plugin's settings, and hands everything else to
//! the [`Plugin`]: the plugin writes its handlers and tools, never the protocol around them.

use crate::outbox::Outbox;
use crate::rpc::{self, Message, RpcError};
use crate::tools::{MCP_PROTOCOL_VERSION, ToolCall, ToolResult};
use serde_json::{Value, json};

/// The notification carrying new settings, `{ changed, settings }`.
pub const SETTINGS_CHANGED: &str = "papote/settings.changed";
/// The `_meta` key of `initialize` that carries the resolved settings.
pub const SETTINGS_META: &str = "papote/settings";
/// The notification a due timer hands the plugin, `{ id }` ([`Outbox::every`]).
pub const TIMER: &str = "papote/timer";

/// A plugin backend's own part. Every method but the names has a default, so a plugin writes
/// only what it offers. Each gets the [`Outbox`] to queue notifications, sent after the answer.
///
/// The methods are called one at a time, in the order the messages came: a component is
/// single-threaded and the runner hands it one message at a time.
pub trait Plugin {
    /// The plugin's id, for `initialize`'s `serverInfo` and the log.
    const NAME: &'static str;
    /// Its version: `env!("CARGO_PKG_VERSION")` in the plugin's crate.
    const VERSION: &'static str;
    /// Whether it reads settings: if so and none came with `initialize` (a component restarted
    /// after a trap), they are asked of Papote before the first other request.
    const SETTINGS: bool = false;

    /// The tools, as `tools/list` answers them: `[{ name, description, inputSchema }]`.
    fn tools(&self) -> Value {
        json!([])
    }

    /// Runs a tool. An `Err` is a result with `isError` and that text, for the model to read.
    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        let _ = out;
        Err(format!("Unknown tool {}.", call.name))
    }

    /// The calls it answers only by relaying one `browser.*` request, which the runner may
    /// answer beside the component ([`crate::relay`]); listed in the `initialize` answer. It
    /// must still answer them in [`Plugin::handle`]: a runner that knows no relays hands them on.
    fn relays(&self) -> Vec<crate::Relay> {
        Vec::new()
    }

    /// Answers any other request: a view's call, a status item's handler, a slot's contributor.
    /// A name it has none for answers [`RpcError::no_method`].
    fn handle(
        &mut self,
        method: &str,
        params: &Value,
        out: &mut Outbox,
    ) -> Result<Value, RpcError> {
        let _ = (params, out);
        Err(RpcError::no_method(method))
    }

    /// Hears a notification other than the settings' and the timers' (`slot.changed`,
    /// `notifications/cancelled`…). Never answered.
    fn notification(&mut self, method: &str, params: &Value, out: &mut Outbox) {
        let _ = (method, params, out);
    }

    /// A tick of timer `id`, set with [`Outbox::every`]: the plugin's own clock. What it queues
    /// in `out` goes out when it returns, as after any call; it may stop or change its timers
    /// there too. Bounded by the handler time limit, as a call is.
    fn timer(&mut self, id: &str, out: &mut Outbox) {
        let _ = (id, out);
    }

    /// Takes the resolved settings, an object by setting key: from `initialize`, from
    /// [`SETTINGS_CHANGED`], or asked of Papote. A value that is not one keeps its default
    /// (Papote checked them against the manifest).
    fn settings(&mut self, values: &Value, out: &mut Outbox) {
        let _ = (values, out);
    }
}

/// Asks Papote for the settings: `papote:plugin/settings`.`get` in the component.
type FetchSettings = Box<dyn FnMut() -> Result<String, String>>;

/// A [`Plugin`] behind the protocol. The component's entry ([`export_plugin!`](crate::export_plugin))
/// holds one; a native test holds one too and calls [`Server::handle`] with JSON text.
pub struct Server<P> {
    /// The plugin, for a test to look into.
    pub plugin: P,
    out: Outbox,
    settings_known: bool,
    /// Papote was asked for the settings once: a failure is not asked again on every request.
    settings_asked: bool,
    fetch_settings: FetchSettings,
}

impl<P: Plugin> Server<P> {
    /// Serves `plugin`. Without [`Server::with_settings`], settings come only as Papote sends them.
    pub fn new(plugin: P) -> Self {
        Self {
            plugin,
            out: Outbox::default(),
            settings_known: false,
            settings_asked: false,
            fetch_settings: Box::new(|| Err("no host to ask".into())),
        }
    }

    /// Asks `fetch` for the settings when [`Plugin::SETTINGS`] and none came yet.
    pub fn with_settings(
        mut self,
        fetch: impl FnMut() -> Result<String, String> + 'static,
    ) -> Self {
        self.fetch_settings = Box::new(fetch);
        self
    }

    /// The notifications queued by the last messages: the entry takes and sends them after each
    /// answer; a test reads them.
    pub fn outbox(&mut self) -> &mut Outbox {
        &mut self.out
    }

    /// Answers one message: `None` for a notification.
    pub fn handle(&mut self, message: &str) -> Option<String> {
        let Message { id, method, params } = match Message::parse(message) {
            Ok(m) => m,
            Err(answer) => return answer,
        };
        let Some(id) = id else {
            self.notified(&method, &params);
            return None;
        };
        if method == "initialize" {
            if let Some(values) = params.get("_meta").and_then(|m| m.get(SETTINGS_META)) {
                self.apply_settings(values);
            }
        } else if P::SETTINGS && !self.settings_known && !self.settings_asked {
            self.ask_settings();
        }
        Some(rpc::answer(id, self.request(&method, &params)))
    }

    fn request(&mut self, method: &str, params: &Value) -> Result<Value, RpcError> {
        let out = &mut self.out;
        match method {
            "initialize" => Ok(crate::relay::listed(
                json!({
                    "protocolVersion": MCP_PROTOCOL_VERSION,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": P::NAME, "version": P::VERSION },
                }),
                &self.plugin.relays(),
            )),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": self.plugin.tools() })),
            "tools/call" => {
                let answer = self.plugin.call_tool(ToolCall::parse(params), out);
                Ok(answer.unwrap_or_else(ToolResult::error).to_json())
            }
            _ => self.plugin.handle(method, params, out),
        }
    }

    fn notified(&mut self, method: &str, params: &Value) {
        if method == SETTINGS_CHANGED {
            self.apply_settings(&params["settings"]);
        } else if method == TIMER {
            match params["id"].as_str() {
                Some(id) => self.plugin.timer(id, &mut self.out),
                None => eprintln!("{}: a timer tick without an id: {params}", P::NAME),
            }
        } else {
            self.plugin.notification(method, params, &mut self.out);
        }
    }

    fn apply_settings(&mut self, values: &Value) {
        self.settings_known = true;
        self.plugin.settings(values, &mut self.out);
    }

    /// A component restarted after a trap lost the settings `initialize` carried: ask once (a
    /// `settings` notice from Papote still updates them later).
    fn ask_settings(&mut self) {
        self.settings_asked = true;
        let fetched = (self.fetch_settings)()
            .and_then(|text| serde_json::from_str::<Value>(&text).map_err(|e| e.to_string()));
        match fetched {
            Ok(values) => self.apply_settings(&values),
            Err(why) => eprintln!(
                "{}: no settings from Papote ({why}); the manifest's defaults apply",
                P::NAME
            ),
        }
    }
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
