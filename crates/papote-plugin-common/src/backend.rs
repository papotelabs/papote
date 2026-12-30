//! The plugin's part of the protocol that every language-server plugin shares: the server
//! started on first use (and again after it stopped), the agent's tools, the editor's handlers,
//! and the timer `lsp` that reads the server's notifications while it runs. A plugin's
//! `papote_plugin_sdk::Plugin` forwards to a [`Backend`] and adds what is its own.

use std::time::Duration;

use papote_plugin_sdk::{Outbox, RpcError};
use serde_json::{Value, json};

use crate::editor;
use crate::host::Host;
use crate::server::Server;
use crate::session::Session;
use crate::tools;

/// The timer that reads the server's notifications between calls.
pub const TIMER: &str = "lsp";
const TICK_MS: u32 = 500;

/// A plugin's host, settings and running server `S`.
pub struct Backend<S: Server> {
    host: Box<dyn Host>,
    settings: Value,
    session: Option<Session<S>>,
}

impl<S: Server> Backend<S> {
    /// A backend on `host`, with no settings yet and no server running.
    pub fn new(host: Box<dyn Host>) -> Self {
        Self {
            host,
            settings: json!({}),
            session: None,
        }
    }

    /// The host, for what the plugin does without the server (a program of its own).
    pub fn host_mut(&mut self) -> &mut dyn Host {
        self.host.as_mut()
    }

    /// The longest wait for an agent's question (the setting `requestTimeout`).
    fn timeout(&self) -> Duration {
        Duration::from_secs(
            self.settings
                .get("requestTimeout")
                .and_then(Value::as_u64)
                .unwrap_or(15)
                .clamp(1, 60),
        )
    }

    /// The running server, started if it is not (or no longer).
    fn session(&mut self) -> Result<&mut Session<S>, String> {
        if self
            .session
            .as_ref()
            .is_some_and(|session| session.ended().is_some())
        {
            self.session = None;
        }
        if self.session.is_none() {
            self.session = Some(S::start(self.host.as_mut(), &self.settings)?);
        }
        self.session
            .as_mut()
            .ok_or_else(|| format!("{} did not start", S::NAME))
    }

    /// Keeps the timer on while the server runs, and off once it does not.
    fn timer_for_session(&self, out: &mut Outbox) {
        if self
            .session
            .as_ref()
            .is_some_and(|session| session.ended().is_none())
        {
            out.every(TIMER, TICK_MS);
        } else {
            out.stop_timer(TIMER);
        }
    }

    /// Runs the agent's tool `name` ([`tools::NAMES`]), starting the server if need be.
    pub fn call_tool(
        &mut self,
        name: &str,
        arguments: &Value,
        out: &mut Outbox,
    ) -> Result<Value, String> {
        if !tools::NAMES.contains(&name) {
            return Err(format!("Unknown tool {name}."));
        }
        let timeout = self.timeout();
        let started = self.session().map(|_| ());
        let answer = started.and_then(|()| {
            let host = self.host.as_ref();
            let session = self
                .session
                .as_mut()
                .ok_or_else(|| format!("{} did not start", S::NAME))?;
            tools::call(session, host, name, arguments, timeout)
        });
        self.timer_for_session(out);
        answer
    }

    /// Files' editor slots. A file the server does not handle gets nothing, and starts nothing.
    pub fn handle(
        &mut self,
        method: &str,
        params: &Value,
        out: &mut Outbox,
    ) -> Result<Value, RpcError> {
        if !editor::HANDLERS.contains(&method) {
            return Err(RpcError::no_method(method));
        }
        if method == editor::WORKSPACE_SYMBOLS {
            let started = self.session().map(|_| ());
            let answer = started.and_then(|()| {
                let host = self.host.as_ref();
                let session = self
                    .session
                    .as_mut()
                    .ok_or_else(|| format!("{} did not start", S::NAME))?;
                // A project not loaded yet has no symbols to give: none yet, as from a busy server.
                if !editor::tended(session, host)? {
                    return Ok(json!({ "items": [] }));
                }
                editor::workspace_symbols(session, params)
            });
            self.timer_for_session(out);
            return answer.map_err(RpcError::failed);
        }
        let saving = method == editor::FORMAT_ON_SAVE;
        // The save chain's answer is its `args`, unchanged when there is nothing to format.
        let unchanged = || params.get("args").cloned().unwrap_or_else(|| json!({}));
        let Some(path) = editor::source_path::<S>(params).map_err(RpcError::invalid_params)? else {
            return Ok(if saving {
                unchanged()
            } else {
                editor::none(params)
            });
        };
        let started = self.session().map(|_| ());
        if saving && let Err(why) = &started {
            eprintln!("{}: not formatted on save: {why}", S::NAME);
            return Ok(unchanged());
        }
        let answer = started.and_then(|()| {
            let host = self.host.as_ref();
            let session = self
                .session
                .as_mut()
                .ok_or_else(|| format!("{} did not start", S::NAME))?;
            editor::call(session, host, method, &path, params)
        });
        self.timer_for_session(out);
        answer.map_err(RpcError::failed)
    }

    /// A tick of timer `id`: reads the server's notifications, and lets the plugin act on them
    /// ([`Server::tend`]); when it refuses, the server is stopped, and the next call starts it
    /// again (its start checks again).
    pub fn timer(&mut self, id: &str, out: &mut Outbox) {
        if id == TIMER
            && let Some(session) = self.session.as_mut()
            && session.ended().is_none()
        {
            session.pump(0);
            if session.ended().is_none()
                && let Err(why) = S::tend(session, self.host.as_ref())
            {
                eprintln!("{}: stopped: {why}", S::NAME);
                session.stop_because(&why);
            }
        }
        self.timer_for_session(out);
    }

    /// Stops the running server, if any, and its timer: after an idle period with no call (a
    /// running server is a spawned program, which keeps the plugin from its idle stop), or when
    /// a setting it reads only at its start changed. The next call starts a new one. Whether a
    /// server was running.
    pub fn stop(&mut self, out: &mut Outbox) -> bool {
        let running = match self.session.take() {
            Some(mut session) if session.ended().is_none() => {
                session.stop();
                true
            }
            _ => false,
        };
        out.stop_timer(TIMER);
        running
    }

    /// The workspace folder the running server was started on, as the host names it; `None`
    /// while none runs. A tool given another working folder (a conversation's worktree) can
    /// compare it with this one and refuse rather than answer about the wrong folder.
    pub fn session_root(&self) -> Option<&str> {
        self.session
            .as_ref()
            .filter(|session| session.ended().is_none())
            .map(Session::root)
    }

    /// Takes the plugin's settings, and gives the running server its configuration from them.
    pub fn settings(&mut self, values: &Value) {
        self.settings = values.clone();
        if let Some(session) = self.session.as_mut() {
            session.configure(S::config_of(values));
        }
    }
}
