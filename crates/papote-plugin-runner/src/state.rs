//! What a component's host functions see: the store's data, built afresh for each instance
//! around the one WASI context of the runner, and the line writer they share with the stdin loop.

use std::sync::Arc;
use std::time::Duration;

use wasmtime::component::ResourceTable;
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};
use wasmtime_wasi_http::body::HyperOutgoingBody;
use wasmtime_wasi_http::types::{HostFutureIncomingResponse, OutgoingRequestConfig};
use wasmtime_wasi_http::{HttpResult, WasiHttpCtx, WasiHttpView};

use crate::broker::Broker;
use crate::files::{Fs, Places};
use crate::held::{Budget, Held};
use crate::limits::MemoryCap;
use crate::lines::NOTIFY_BACKLOG;
use crate::plugin::bindings::papote::plugin::trash::TrashError;
use crate::timers::Timers;
use papote_core::plugin::activity::ACTIVITY;
use papote_core::plugin::mcp::MAX_LINE;

#[cfg(test)]
pub use crate::lines::Captured;
pub use crate::lines::Lines;

/// The store's data: the WASI and HTTP contexts, the memory cap, the channel and the broker.
pub struct State {
    wasi: WasiCtx,
    http: WasiHttpCtx,
    table: ResourceTable,
    /// The memory cap, consulted by wasmtime at each growth.
    pub limits: MemoryCap,
    lines: Lines,
    broker: Arc<Broker>,
    /// Where each of this instance's file descriptors is on the host ([`crate::files`]).
    places: Places,
    /// The plugin's timers, shared with the runner's loop, which delivers their ticks.
    timers: Timers,
    /// The allowance of the call under way (or of the instantiation), which the epoch
    /// deadline's callback reads ([`State::time_left`]).
    pub budget: Budget,
}

impl State {
    /// A fresh store's data around `wasi`, the context built once at start
    /// ([`crate::preopen::context`]): a new resource table, HTTP context and memory cap of
    /// `memory` bytes, but the same pre-opened handles, so that a new instance never opens a
    /// granted folder again by its path. `timers` are the runner's, which it clears when the
    /// instance is started again.
    pub fn new(
        wasi: WasiCtx,
        memory: usize,
        lines: Lines,
        broker: Arc<Broker>,
        timers: Timers,
    ) -> Self {
        Self {
            wasi,
            http: WasiHttpCtx::new(),
            table: ResourceTable::new(),
            limits: MemoryCap::new(memory),
            lines,
            broker,
            places: Places::new(),
            timers,
            budget: Budget::new(Duration::ZERO, &Held::default()),
        }
    }

    /// What is left of the call's allowance, the time held for the person excluded, or of the
    /// time its last progress report gave it, whichever is longer ([`crate::progress_window`]).
    pub fn time_left(&self) -> Duration {
        self.budget
            .remaining(&self.broker.held, Duration::ZERO)
            .max(self.broker.progress.left(Duration::ZERO))
    }

    /// Starts the allowance of a call, or of an instantiation, of `limit`.
    pub fn start_budget(&mut self, limit: Duration) {
        self.budget = Budget::new(limit, &self.broker.held);
    }

    /// The WASI context, handed on to the next instance's store.
    pub fn into_wasi(self) -> WasiCtx {
        self.wasi
    }

    /// The watched filesystem host over this store's WASI context ([`crate::files`]).
    pub fn fs(&mut self) -> Fs<'_> {
        Fs {
            view: WasiCtxView {
                ctx: &mut self.wasi,
                table: &mut self.table,
            },
            places: &mut self.places,
            broker: &self.broker,
        }
    }

    /// The name-lookup host over this store's WASI context ([`crate::lookups`]).
    pub fn lookup(&mut self) -> crate::lookups::Lookup<'_> {
        crate::lookups::Lookup {
            view: WasiCtxView {
                ctx: &mut self.wasi,
                table: &mut self.table,
            },
            broker: &self.broker,
        }
    }

    /// The resource table (where the plugin's children live) and the broker.
    pub fn parts(&mut self) -> (&mut ResourceTable, &Arc<Broker>) {
        (&mut self.table, &self.broker)
    }
}

impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl WasiHttpView for State {
    fn ctx(&mut self) -> &mut WasiHttpCtx {
        &mut self.http
    }

    fn table(&mut self) -> &mut ResourceTable {
        &mut self.table
    }

    /// Every outgoing request, redirects included, comes here: checked against the grant,
    /// sent to the address checked, reported ([`crate::network`]).
    fn send_request(
        &mut self,
        request: hyper::Request<HyperOutgoingBody>,
        config: OutgoingRequestConfig,
    ) -> HttpResult<HostFutureIncomingResponse> {
        Ok(crate::network::send(self.broker.clone(), request, config))
    }
}

/// The `papote:plugin/secrets` import: a declared secret's value, asked of the core, which
/// logs the read.
impl crate::plugin::bindings::papote::plugin::secrets::Host for State {
    async fn read(&mut self, id: String) -> Result<String, String> {
        self.broker.secret(&id).await
    }
}

/// The `papote:plugin/settings` import: the plugin's settings, asked of the core.
impl crate::plugin::bindings::papote::plugin::settings::Host for State {
    async fn get(&mut self) -> Result<String, String> {
        self.broker.settings().await
    }
}

/// The `papote:plugin/slots` import: the contributors of a slot the plugin offers, called by
/// the core, which checks that the plugin owns the slot.
impl crate::plugin::bindings::papote::plugin::slots::Host for State {
    async fn call(&mut self, params: String) -> Result<String, String> {
        self.broker.slot_call(&params).await
    }

    async fn contributions(&mut self, params: String) -> Result<String, String> {
        self.broker.slot_list(&params).await
    }
}

/// The `papote:plugin/claude` import: the Claude Code provider's status, asked of the core.
impl crate::plugin::bindings::papote::plugin::claude::Host for State {
    async fn status(&mut self, params: String) -> Result<String, String> {
        self.broker.claude_status(&params).await
    }
}

/// The `papote:plugin/provider` import: its own provider's status, or a check of it again,
/// asked of the core, which checks that the provider is the plugin's own (and for `detect`, the
/// grant).
impl crate::plugin::bindings::papote::plugin::provider::Host for State {
    async fn status(&mut self, params: String) -> Result<String, String> {
        self.broker.provider_status(&params).await
    }

    async fn detect(&mut self, params: String) -> Result<String, String> {
        self.broker.provider_detect(&params).await
    }
}

/// The `papote:plugin/anthropic` import: where the Anthropic API key is, asked of the core.
impl crate::plugin::bindings::papote::plugin::anthropic::Host for State {
    async fn status(&mut self, params: String) -> Result<String, String> {
        self.broker.anthropic_status(&params).await
    }
}

/// The `papote:plugin/browser` import: the core's browser, for the caller of the message being
/// served ([`crate::broker::Broker::browser`]); the core checks the grant.
impl crate::plugin::bindings::papote::plugin::browser::Host for State {
    async fn request(&mut self, method: String, params: String) -> Result<String, String> {
        self.broker.browser(&method, &params).await
    }
}

/// The `papote:plugin/terminal` import: the core's terminals, for the caller of the message
/// being served ([`crate::core::Core::terminal`]); the core checks the grant.
impl crate::plugin::bindings::papote::plugin::terminal::Host for State {
    async fn request(&mut self, method: String, params: String) -> Result<String, String> {
        let serving = self.broker.serving();
        let answer = self.broker.core.terminal(&method, serving, &params).await?;
        Ok(answer.to_string())
    }
}

/// The `papote:plugin/run` import: the core's runs, for the caller of the message being served
/// ([`crate::core::Core::run`]); the core checks the grant.
impl crate::plugin::bindings::papote::plugin::run::Host for State {
    async fn request(&mut self, method: String, params: String) -> Result<String, String> {
        let serving = self.broker.serving();
        let answer = self.broker.core.run(&method, serving, &params).await?;
        Ok(answer.to_string())
    }
}

/// The `papote:plugin/conversation` import: the workspace's conversations, the one whose tool
/// call is being served for a tag ([`crate::core::Core::conversation`]).
impl crate::plugin::bindings::papote::plugin::conversation::Host for State {
    async fn request(&mut self, method: String, params: String) -> Result<String, String> {
        let serving = self.broker.serving();
        let answer = self
            .broker
            .core
            .conversation(&method, serving, &params)
            .await?;
        Ok(answer.to_string())
    }
}

/// The `papote:plugin/confirm` import: the person's go-ahead, asked during the conversation's
/// tool call being served ([`crate::broker::Broker::confirm`]); the call's clocks stop meanwhile.
impl crate::plugin::bindings::papote::plugin::confirm::Host for State {
    async fn request(&mut self, method: String, params: String) -> Result<String, String> {
        self.broker.confirm(&method, &params).await
    }
}

/// The `papote:plugin/automation` import: the core's automations
/// ([`crate::core::Core::automation`]); the core checks the grant at each request.
impl crate::plugin::bindings::papote::plugin::automation::Host for State {
    async fn request(&mut self, method: String, params: String) -> Result<String, String> {
        let serving = self.broker.serving();
        let answer = self
            .broker
            .core
            .automation(&method, serving, &params)
            .await?;
        Ok(answer.to_string())
    }
}

/// The `papote:plugin/accounts` import: the person's connected accounts, granted to the plugin
/// ([`crate::broker::Broker::accounts`]); never a token.
impl crate::plugin::bindings::papote::plugin::accounts::Host for State {
    async fn request(&mut self, method: String, params: String) -> Result<String, String> {
        self.broker.accounts(&method, &params).await
    }
}

/// The `papote:plugin/trash` import: the system trash with an undo copy ([`crate::trash`]).
impl crate::plugin::bindings::papote::plugin::trash::Host for State {
    async fn trash(&mut self, path: String) -> Result<Option<String>, TrashError> {
        crate::trash::trash_guest(&self.broker, path)
            .await
            .map_err(TrashError::from)
    }

    async fn restore(&mut self, token: String) -> Result<(), TrashError> {
        crate::trash::restore_token(&self.broker, token)
            .await
            .map_err(TrashError::from)
    }
}

impl From<crate::trash::Failure> for TrashError {
    fn from(failure: crate::trash::Failure) -> Self {
        use crate::trash::Failure;
        match failure {
            Failure::NotGranted(m) => Self::NotGranted(m),
            Failure::NotFound(m) => Self::NotFound(m),
            Failure::Unsupported(m) => Self::Unsupported(m),
            Failure::Exists(m) => Self::Exists(m),
            Failure::Expired => Self::Expired,
            Failure::Failed(m) => Self::Failed(m),
        }
    }
}

/// The `papote:plugin/timers` import: the plugin's own clock ([`crate::timers`]).
impl crate::plugin::bindings::papote::plugin::timers::Host for State {
    fn set(&mut self, id: String, every_ms: u32) -> Result<(), String> {
        self.timers.set(&id, every_ms, std::time::Instant::now())
    }

    fn clear(&mut self, id: String) {
        self.timers.clear(&id);
    }
}

/// The `papote:plugin/host` import.
impl crate::plugin::bindings::papote::plugin::host::Host for State {
    fn notify(&mut self, message: String) {
        // Only a notification goes through: a line with an `id` would pass for an answer to one
        // of the core's requests, and a bad line would break the channel.
        let Some(line) = notification(&message) else {
            eprintln!("runner: dropped a message that is not a notification: {message:.200}");
            return;
        };
        // The host would stop the plugin for a longer line: dropped here, the component kept.
        if line.len() > MAX_LINE {
            eprintln!(
                "runner: dropped a notification over {MAX_LINE} bytes ({} bytes): {line:.120}",
                line.len()
            );
            return;
        }
        // The call's own progress moves its end, relayed or not.
        self.broker.progress.heard(&line);
        // A core behind by a backlog (a component notifying in a tight loop) loses notifications
        // rather than holding the runner's memory.
        match self.lines.send_unless_behind(&line, NOTIFY_BACKLOG) {
            Ok(true) => {}
            Ok(false) => eprintln!("runner: dropped a notification: the core is behind"),
            Err(e) => eprintln!("runner: cannot relay a notification: {e}"),
        }
    }
}

/// `message` as one line, if it is a JSON-RPC notification: an object with a string `method`
/// and no `id`. Re-serialized, so a raw newline inside cannot split it into two lines.
pub fn notification(message: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(message).ok()?;
    let object = value.as_object()?;
    if !object.get("method").is_some_and(|m| m.is_string()) || object.contains_key("id") {
        return None;
    }
    // `activity` is the runner's own report: a component cannot forge one.
    if object.get("method").and_then(|m| m.as_str()) == Some(ACTIVITY) {
        return None;
    }
    Some(value.to_string())
}

#[cfg(test)]
mod tests {
    use super::notification;

    #[test]
    fn only_notifications_are_relayed() {
        assert!(
            notification(r#"{"jsonrpc":"2.0","method":"status.changed","params":{}}"#).is_some()
        );
        assert!(notification(r#"{"jsonrpc":"2.0","id":1,"result":{}}"#).is_none());
        assert!(notification(r#"{"jsonrpc":"2.0","id":1,"method":"x"}"#).is_none());
        assert!(notification("[1]").is_none());
        assert!(
            notification(r#"{"method":"activity","params":{}}"#).is_none(),
            "the runner's own"
        );
        assert!(notification("not json").is_none());
        assert_eq!(
            notification("{\"method\":\"a\",\n\"params\":{}}").as_deref(),
            Some(r#"{"method":"a","params":{}}"#)
        );
    }
}
