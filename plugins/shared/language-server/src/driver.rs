//! The plugin's part that both language-server plugins share: the common crate's `Backend`, with
//! the server's life and the answers' size in the plugin's hands.
//!
//! - **Idle.** The host counts a running program as use, so while the server runs the plugin is
//!   never stopped idle. The plugin stops its server once it has had no call for the setting
//!   `idleMinutes` (10 by default, 0: never); the host's own idle stop can then come.
//! - **Settings.** A setting the server reads only at its start (which TypeScript to run, a trust
//!   setting) has no effect on a running server: when one of those changes, the server is
//!   stopped, and the next call starts it with the new value.
//! - **Starts** are bounded by the call's limit ([`budget`]).
//! - **`diagnostics`** answers at most [`MAX_DIAGNOSTICS`] items, errors first.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use papote_plugin_common::backend::{Backend, TIMER};
use papote_plugin_common::host::Host;
use papote_plugin_common::server::Server;
use papote_plugin_sdk::{Outbox, RpcError};
use serde_json::{Value, json};

use crate::budget;
use crate::switch::{Switch, switched};

/// The setting that says after how many minutes without a call the server stops.
pub const IDLE_SETTING: &str = "idleMinutes";
const DEFAULT_IDLE_MINUTES: u64 = 10;
/// The diagnostics one `diagnostics` answer lists at most.
pub const MAX_DIAGNOSTICS: usize = 200;

/// A language-server plugin's backend.
pub struct Driver<S: Server> {
    backend: Backend<S>,
    switch: Switch,
    settings: Value,
    last_use: Instant,
    restart_on: &'static [&'static str],
}

impl<S: Server> Driver<S> {
    /// The backend on the runner `host`. A change of a setting in `restart_on` restarts the server.
    pub fn new(host: Box<dyn Host>, restart_on: &'static [&'static str]) -> Self {
        let (host, switch) = switched(host);
        Self { backend: Backend::new(Box::new(host)), switch, settings: json!({}), last_use: Instant::now(), restart_on }
    }

    /// The host, for what the plugin runs without the server.
    pub fn host_mut(&mut self) -> &mut dyn Host {
        self.backend.host_mut()
    }

    /// The plugin's settings, as last given.
    pub fn settings(&self) -> &Value {
        &self.settings
    }

    /// Runs the agent's tool `name`, starting the server if need be.
    pub fn call_tool(&mut self, name: &str, arguments: &Value, out: &mut Outbox) -> Result<Value, String> {
        let answer = budget::within(budget::TOOL, || self.backend.call_tool(name, arguments, out));
        self.last_use = Instant::now();
        answer.map(|answer| if name == "diagnostics" { capped(answer) } else { answer })
    }

    /// Files' editor slots.
    pub fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        let answer = budget::within(budget::HANDLER, || self.backend.handle(method, params, out));
        self.last_use = Instant::now();
        answer
    }

    /// A tick of timer `id`: the server is stopped when idle, else its notifications are read.
    pub fn timer(&mut self, id: &str, out: &mut Outbox) {
        self.timer_at(id, out, Instant::now());
    }

    /// [`Self::timer`] as if the tick came at `now`: tests move time forward rather than the last
    /// use back, since an `Instant` before the machine's start cannot exist on every platform.
    pub(crate) fn timer_at(&mut self, id: &str, out: &mut Outbox, now: Instant) {
        let unused = now.saturating_duration_since(self.last_use);
        if id == TIMER && self.idle_for().is_some_and(|limit| unused >= limit) {
            self.stop_server(out);
            return;
        }
        self.backend.timer(id, out);
    }

    /// New settings: given to the running server, which is stopped when one it reads only at its
    /// start changed.
    pub fn set_settings(&mut self, values: &Value, out: &mut Outbox) {
        let restart = self.restart_on.iter().any(|key| self.settings.get(key) != values.get(key));
        self.settings = values.clone();
        if restart {
            self.stop_server(out);
        }
        self.backend.settings(values);
    }

    /// How long without a call stops the server; `None`: never.
    fn idle_for(&self) -> Option<Duration> {
        let minutes = self.settings.get(IDLE_SETTING).and_then(Value::as_u64).unwrap_or(DEFAULT_IDLE_MINUTES);
        (minutes > 0).then(|| Duration::from_secs(minutes.saturating_mul(60)))
    }

    /// Stops the server, and has the session see it (its timer stops with it).
    fn stop_server(&mut self, out: &mut Outbox) {
        if self.switch.stop() {
            self.backend.timer(TIMER, out);
        }
    }
}

/// A `diagnostics` answer with at most [`MAX_DIAGNOSTICS`] items, errors first, then warnings,
/// then the rest; each file keeps its items in order. The counts stay the whole workspace's.
pub fn capped(mut answer: Value) -> Value {
    let Some(files) = answer.get("files").and_then(Value::as_array) else { return answer };
    let total: usize = files.iter().map(|file| file["items"].as_array().map_or(0, Vec::len)).sum();
    if total <= MAX_DIAGNOSTICS {
        return answer;
    }
    let rank = |item: &Value| match item["severity"].as_str() {
        Some("error") => 0,
        Some("warning") => 1,
        _ => 2,
    };
    let mut kept = BTreeSet::new();
    for wanted in 0..3 {
        for (f, file) in files.iter().enumerate() {
            for (i, item) in file["items"].as_array().into_iter().flatten().enumerate() {
                if kept.len() < MAX_DIAGNOSTICS && rank(item) == wanted {
                    kept.insert((f, i));
                }
            }
        }
    }
    let files: Vec<Value> = files
        .iter()
        .enumerate()
        .filter_map(|(f, file)| {
            let items: Vec<Value> =
                file["items"].as_array().into_iter().flatten().enumerate().filter(|(i, _)| kept.contains(&(f, *i))).map(|(_, item)| item.clone()).collect();
            (!items.is_empty()).then(|| json!({ "path": file["path"], "items": items }))
        })
        .collect();
    answer["files"] = json!(files);
    answer["truncated"] = json!(format!("the first {MAX_DIAGNOSTICS} of {total} diagnostics are listed, errors first: give a path for one file's whole list"));
    answer
}
