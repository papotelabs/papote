//! What a component's host functions see: the store's data, built afresh for each instance
//! around the one WASI context of the runner, and the line writer they share with the stdin loop.

use std::io::Write;
use std::sync::{Arc, Mutex};

use wasmtime::component::ResourceTable;
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};
use wasmtime_wasi_http::body::HyperOutgoingBody;
use wasmtime_wasi_http::types::{HostFutureIncomingResponse, OutgoingRequestConfig};
use wasmtime_wasi_http::{HttpResult, WasiHttpCtx, WasiHttpView};

use crate::broker::Broker;
use crate::files::{Fs, Places};
use crate::limits::MemoryCap;
use crate::plugin::bindings::papote::plugin::trash::TrashError;
use crate::timers::Timers;
use papote_core::plugin::activity::ACTIVITY;
use papote_core::plugin::mcp::MAX_LINE;

/// Writes whole lines to the runner's stdout, the channel to the core. Shared by the stdin loop
/// (answers) and the host functions (notifications), so lines never interleave.
#[derive(Clone)]
pub struct Lines(Arc<Mutex<Box<dyn Write + Send>>>);

impl Lines {
    /// The runner's own stdout.
    pub fn stdout() -> Self {
        Self(Arc::new(Mutex::new(Box::new(std::io::stdout()))))
    }

    /// Lines kept in memory, for tests.
    #[cfg(test)]
    pub fn captured() -> (Self, Captured) {
        let captured = Captured::default();
        (
            Self(Arc::new(Mutex::new(Box::new(captured.clone())))),
            captured,
        )
    }

    /// Lines written to `out`, for tests (a broken channel).
    #[cfg(test)]
    pub fn from_writer(out: Box<dyn Write + Send>) -> Self {
        Self(Arc::new(Mutex::new(out)))
    }

    /// Lines thrown away, for tests.
    #[cfg(test)]
    pub fn sink() -> Self {
        Self(Arc::new(Mutex::new(Box::new(std::io::sink()))))
    }

    /// Writes `line` and a newline, then flushes. A broken stdout means the core is gone: the
    /// error is returned and the caller ends the runner.
    pub fn send(&self, line: &str) -> std::io::Result<()> {
        let mut out = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        out.write_all(line.as_bytes())?;
        out.write_all(b"\n")?;
        out.flush()
    }
}

/// What [`Lines::captured`] wrote.
#[cfg(test)]
#[derive(Clone, Default)]
pub struct Captured(Arc<Mutex<Vec<u8>>>);

#[cfg(test)]
impl Captured {
    /// The lines written so far.
    pub fn lines(&self) -> Vec<String> {
        let bytes = self.0.lock().map(|b| b.clone()).unwrap_or_default();
        String::from_utf8_lossy(&bytes)
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

#[cfg(test)]
impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if let Ok(mut b) = self.0.lock() {
            b.extend_from_slice(buf);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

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
        }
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

/// The `papote:plugin/browser` import: the core's browser, for the caller of the message being
/// served ([`crate::core::Core::browser`]); the core checks the grant.
impl crate::plugin::bindings::papote::plugin::browser::Host for State {
    async fn request(&mut self, method: String, params: String) -> Result<String, String> {
        let serving = self.broker.serving();
        let answer = self.broker.core.browser(&method, serving, &params).await?;
        Ok(answer.to_string())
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
        if let Err(e) = self.lines.send(&line) {
            eprintln!("runner: cannot relay a notification: {e}");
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
