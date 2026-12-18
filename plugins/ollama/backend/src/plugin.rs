//! The one handler, `state.read`: Ollama's version first, which says whether the server answers;
//! then, when it does, its models and the models loaded now, each on its own so a failure of one
//! never hides the other. The protocol and MCP's handshake are `papote-plugin-sdk`'s. The plugin
//! lends no tool and reads no setting.
//!
//! `state.read` answers
//! `{ url, readAt, server, reason, version, models, modelsError, running, runningError }`:
//! - `server`: `up` (the version was read), `down` (nothing answers: Ollama is not running),
//!   `refused` (Papote's sandbox refused the request: the grant is missing) or `error` (something
//!   answered, but not as Ollama does); `reason` says why when it is not `up`;
//! - `models` and `running`: the lists (`api.rs`), or `null` with `modelsError` / `runningError`
//!   when the server is not up or that read failed.

use crate::api::{self, BASE_URL, MAX_BODY, PS_URL, TAGS_URL, VERSION_URL};
use papote_plugin_sdk::{Args, Outbox, RpcError};
use serde_json::{Value, json};
use std::time::Duration;

/// How long connecting may take: Ollama is on this machine, so it answers at once or not at all.
pub const CONNECT: Duration = Duration::from_secs(2);
/// The whole budget of the version's request.
pub const VERSION_TOTAL: Duration = Duration::from_secs(3);
/// The whole budget of each list's request.
pub const LIST_TOTAL: Duration = Duration::from_secs(5);

/// The prefix the runner puts on a refusal of its sandbox.
const SANDBOX_REFUSAL: &str = "refused by the Papote sandbox";

/// What the plugin asks of the network: the component's import, or a test's stand-in.
pub trait Host {
    /// A GET over `wasi:http`: the HTTP status and at most `max` bytes of the body, within `total`.
    fn get(&mut self, url: &str, max: usize, total: Duration) -> Result<(u16, Vec<u8>), String>;
    /// Milliseconds since the Unix epoch.
    fn now_ms(&mut self) -> u64;
}

pub struct Ollama {
    host: Box<dyn Host>,
}

/// Where the server stands after the version's read.
enum Server {
    Up(String),
    Down(String),
    Refused(String),
    Error(String),
}

impl Ollama {
    pub fn new(host: Box<dyn Host>) -> Self {
        Ollama { host }
    }

    fn state(&mut self, params: &Value) -> Result<Value, RpcError> {
        Args::new(params)
            .only(&[])
            .map_err(RpcError::invalid_params)?;
        let read_at = self.host.now_ms();
        let (server, reason, version) = match self.server() {
            Server::Up(version) => ("up", None, Some(version)),
            Server::Down(why) => ("down", Some(why), None),
            Server::Refused(why) => ("refused", Some(why), None),
            Server::Error(why) => ("error", Some(why), None),
        };
        let (models, models_error, running, running_error) = if server == "up" {
            let (models, models_error) = split(self.list(TAGS_URL, "/api/tags", api::parse_tags));
            let (running, running_error) = split(self.list(PS_URL, "/api/ps", api::parse_ps));
            (models, models_error, running, running_error)
        } else {
            (None, None, None, None)
        };
        Ok(json!({
            "url": BASE_URL,
            "readAt": read_at,
            "server": server,
            "reason": reason,
            "version": version,
            "models": models,
            "modelsError": models_error,
            "running": running,
            "runningError": running_error,
        }))
    }

    /// The version's read, which says whether Ollama answers.
    fn server(&mut self) -> Server {
        match self.host.get(VERSION_URL, MAX_BODY, VERSION_TOTAL) {
            Err(why) if why.starts_with(SANDBOX_REFUSAL) => Server::Refused(why),
            Err(why) => Server::Down(why),
            Ok((200, body)) => match api::parse_version(&body) {
                Ok(version) => Server::Up(version),
                Err(why) => Server::Error(why),
            },
            Ok((code, _)) => Server::Error(format!(
                "{BASE_URL}/api/version answered HTTP {code}: something other than Ollama may be listening there"
            )),
        }
    }

    fn list(
        &mut self,
        url: &str,
        path: &str,
        parse: fn(&[u8]) -> Result<Vec<Value>, String>,
    ) -> Result<Vec<Value>, String> {
        let (code, body) = self.host.get(url, MAX_BODY, LIST_TOTAL)?;
        if code != 200 {
            return Err(format!("Ollama's {path} answered HTTP {code}"));
        }
        parse(&body)
    }
}

/// A list's read as the answer's two fields: the list, or why there is none.
fn split(read: Result<Vec<Value>, String>) -> (Option<Vec<Value>>, Option<String>) {
    match read {
        Ok(list) => (Some(list), None),
        Err(why) => (None, Some(why)),
    }
}

impl papote_plugin_sdk::Plugin for Ollama {
    const NAME: &'static str = "ollama";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn handle(
        &mut self,
        method: &str,
        params: &Value,
        _out: &mut Outbox,
    ) -> Result<Value, RpcError> {
        match method {
            "state.read" => self.state(params),
            _ => Err(RpcError::no_method(method)),
        }
    }
}
