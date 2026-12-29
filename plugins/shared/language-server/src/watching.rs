//! The shared [`Driver`] with the Dashboard's Diagnostics panel on top: what both language-server
//! plugins (Rust, TypeScript) do around each call so the panel sees the server without asking it.
//!
//! The driver's host is [`Watch`]ed. Each call that may start the server is noted before and
//! after (a failure while no server runs is why it did not start), and every open view hears
//! [`CHANGED`](crate::watch::CHANGED) when the panel's answer changed. [`PANEL`] answers from what was seen; [`START`]
//! starts the server as the `status` tool does. A plugin gives its server ([`Server`]'s name and
//! what it does while busy), the settings that restart it, and the reasons of its own probe that
//! mean the server is not installed.

use papote_plugin_common::host::Host;
use papote_plugin_common::server::Server;
use papote_plugin_sdk::background::{BackgroundActivity, BackgroundBegin};
use papote_plugin_sdk::{Outbox, RpcError};
use serde_json::{Value, json};

use crate::driver::Driver;
use crate::watch::{PANEL, START, Watch};

/// The busy server in the tray at the end of Papote's status bar, and what was last said of it.
struct Shown {
    activity: BackgroundActivity,
    detail: Option<String>,
    progress: Option<f64>,
}

/// A driver whose server the Diagnostics panel watches.
pub struct Watching<S: Server> {
    driver: Driver<S>,
    watch: Watch,
    /// The plugin's own reasons for "the server is not installed" (a probe that found none).
    /// A program not granted or blocked is no such reason: see [`crate::launch::not_found`].
    missing: &'static [&'static str],
    /// The server while it is busy (indexing, loading a project), in the status bar's tray.
    shown: Option<Shown>,
}

impl<S: Server> Watching<S> {
    /// The driver on `host`, watched; `restart_on` as [`Driver::new`] takes it, `missing` the
    /// reasons a call fails with when the server is not installed, besides a program not found.
    pub fn new(host: Box<dyn Host>, restart_on: &'static [&'static str], missing: &'static [&'static str]) -> Self {
        let (host, watch) = Watch::host(host, S::SERVER_STATUS);
        Self { driver: Driver::new(Box::new(host), restart_on), watch, missing, shown: None }
    }

    /// Brings the tray in line with what was seen of the server: shown while it is busy, with
    /// what it says it works on and how far it is, and no longer once it is idle or stopped.
    /// The server's messages are read during calls and at the driver's ticks, so this follows
    /// each of them. No estimate: a server says how far it is, never how long it will take.
    fn show(&mut self) {
        let Some((detail, progress)) = self.watch.working() else {
            self.shown = None;
            return;
        };
        match &mut self.shown {
            Some(shown) => {
                if shown.detail != detail {
                    shown.activity.set_detail(detail.as_deref());
                    shown.detail = detail;
                }
                if shown.progress != progress {
                    // Work that gives no figure after work that gave one: the old one goes.
                    match progress {
                        Some(fraction) => shown.activity.set_progress(fraction),
                        None => shown.activity.clear_progress(),
                    }
                    shown.progress = progress;
                }
            }
            None => {
                let mut begin = BackgroundBegin::new(format!("{}: {}", S::NAME, S::BUSY));
                if let Some(detail) = &detail {
                    begin = begin.detail(detail.as_str());
                }
                if let Some(fraction) = progress {
                    begin = begin.progress(fraction);
                }
                self.shown = Some(Shown { activity: begin.start(), detail, progress });
            }
        }
    }

    /// The host, for the plugin's own tools that never start the server.
    pub fn host_mut(&mut self) -> &mut dyn Host {
        self.driver.host_mut()
    }

    /// What the Diagnostics panel shows.
    pub fn panel(&self) -> Value {
        self.watch.panel(S::NAME, S::BUSY)
    }

    /// Tells the views the panel's answer when it changed, and the tray whether the server is busy.
    fn tell(&mut self, out: &mut Outbox) {
        self.watch.tell(out, S::NAME, S::BUSY);
        self.show();
    }

    /// Notes what a call that may have started the server answered. A reason that opens by
    /// saying the server was not found is kept from its remedy on: the panel's title says the
    /// server is not installed, and the reason under it says what to do (a tool's answer, which
    /// stands alone, keeps the whole).
    fn after_call<T>(&self, answer: &Result<T, String>) {
        let Err(reason) = answer else { return };
        if self.missing.contains(&reason.as_str()) {
            self.watch.note_missing();
        }
        let named = format!("{} was not found. ", S::NAME);
        self.watch.after_call::<()>(&Err(reason.strip_prefix(named.as_str()).unwrap_or(reason).to_owned()));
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

    /// An agent's tool, as [`Driver::call_tool`] answers it.
    pub fn call_tool(&mut self, name: &str, arguments: &Value, out: &mut Outbox) -> Result<Value, String> {
        self.watch.before_call();
        let answer = self.driver.call_tool(name, arguments, out);
        self.after_call(&answer);
        self.tell(out);
        answer
    }

    /// The Diagnostics panel's handlers, then the driver's (Files' editor slots).
    pub fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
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

    /// The driver's timer, then the views told of what it changed.
    pub fn timer(&mut self, id: &str, out: &mut Outbox) {
        self.driver.timer(id, out);
        self.tell(out);
    }

    /// New settings for the driver, then the views told of what they changed.
    pub fn set_settings(&mut self, values: &Value, out: &mut Outbox) {
        self.driver.set_settings(values, out);
        self.tell(out);
    }
}
