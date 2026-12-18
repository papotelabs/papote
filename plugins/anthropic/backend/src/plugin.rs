//! The handlers, each called by the views on its own so a failure of one never hides the other
//! (the protocol and MCP's handshake are `papote-plugin-sdk`'s). The plugin lends no tool.
//! - `api.read { fresh? }`: where the provider finds the key (the core's `anthropic.status`),
//!   then, for a key saved in Papote, the models list with the key by reference: whether the API
//!   accepts it, the models and the rate limits (`api::answer`, `api::unsent`).
//! - `status.read { fresh? }`: the API's part of the status page, answering `{ status, readAt }`.
//!
//! Each answer read less than a minute ago is shared between the views, unless `fresh`. The
//! notification `secret.changed` for `apiKey` drops the shared API answer and sends the views the
//! event `key`, so they read again at once.

use crate::api::{self, Found, MODELS_URL};
use crate::service_status::{self, SUMMARY_URL};
use papote_plugin_sdk::{Args, Outbox, RpcError};
use serde_json::{Value, json};

/// How long a read is shared between the views, in milliseconds.
pub const SHARE_MS: u64 = 60_000;
/// The one budget of a request, connecting and reading included: under the handler's 15 s.
pub const GET_TOTAL: std::time::Duration = std::time::Duration::from_secs(12);
/// The secret's id, as `permissions` and the `apiKey` setting declare it.
pub const SECRET_ID: &str = "apiKey";
/// The event sent to the views when the key is saved or cleared.
pub const KEY_EVENT: &str = "key";

/// An HTTP answer: its status, its headers (names as received) and its body.
#[derive(Debug, Clone, Default)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// What the plugin asks of the core and the network: the component's imports, or a test's
/// stand-in.
pub trait Host {
    /// The core's `anthropic.status` with `params`: `{ "apiKey": … }` as text, or why not.
    fn key_status(&mut self, params: &str) -> Result<String, String>;
    /// A GET with `headers` (a value may be a `secret:` reference the runner resolves), at most
    /// `max` bytes of the body. `Err`: the runner's or the network's refusal, as text.
    fn get(&mut self, url: &str, headers: &[(&str, &str)], max: usize) -> Result<Reply, String>;
    /// Milliseconds since the Unix epoch.
    fn now_ms(&mut self) -> u64;
}

pub struct Anthropic {
    host: Box<dyn Host>,
    /// The last API answer and when it was read.
    api: Option<(u64, Value)>,
    /// The last status page answer and when it was read.
    status: Option<(u64, Value)>,
}

impl Anthropic {
    pub fn new(host: Box<dyn Host>) -> Self {
        Anthropic {
            host,
            api: None,
            status: None,
        }
    }

    fn fresh(params: &Value) -> Result<bool, RpcError> {
        let args = Args::new(params);
        args.only(&["fresh"]).map_err(RpcError::invalid_params)?;
        args.flag("fresh").map_err(RpcError::invalid_params)
    }

    /// The shared answer of `slot` when it is less than [`SHARE_MS`] old.
    fn shared(slot: &Option<(u64, Value)>, now: u64) -> Option<Value> {
        slot.as_ref()
            .filter(|(at, _)| now.saturating_sub(*at) < SHARE_MS)
            .map(|(_, v)| v.clone())
    }

    fn api(&mut self, params: &Value) -> Result<Value, RpcError> {
        let fresh = Self::fresh(params)?;
        let now = self.host.now_ms();
        if !fresh && let Some(v) = Self::shared(&self.api, now) {
            return Ok(v);
        }
        let found = api::found(self.host.key_status("{}"));
        let answer = if !found.sendable() {
            api::unsent(found, found, now)
        } else {
            match self.host.get(MODELS_URL, &api::headers(), api::MAX_BODY) {
                Ok(reply) => api::answer(&reply, now),
                // Cleared or locked since the core said, or the core could not say.
                Err(why) => match api::refused_key(&why) {
                    Some(refused) if found == Found::Unknown => api::unsent(found, refused, now),
                    Some(refused) => api::unsent(refused, refused, now),
                    None => return Err(why.into()),
                },
            }
        };
        self.api = Some((now, answer.clone()));
        Ok(answer)
    }

    fn status(&mut self, params: &Value) -> Result<Value, RpcError> {
        let fresh = Self::fresh(params)?;
        let now = self.host.now_ms();
        if !fresh && let Some(v) = Self::shared(&self.status, now) {
            return Ok(v);
        }
        let headers = [("accept", "application/json")];
        let reply = self
            .host
            .get(SUMMARY_URL, &headers, service_status::MAX_BODY)?;
        if reply.status != 200 {
            return Err(format!("status.claude.com answered HTTP {}", reply.status).into());
        }
        let answer = json!({ "status": service_status::parse(&reply.body)?, "readAt": now });
        self.status = Some((now, answer.clone()));
        Ok(answer)
    }
}

/// Whether the key is now saved, when a notification is `secret.changed` for the API key.
pub fn key_changed(method: &str, params: &Value) -> Option<bool> {
    if method != "secret.changed" || params["id"] != SECRET_ID {
        return None;
    }
    Some(params["set"] == true)
}

impl papote_plugin_sdk::Plugin for Anthropic {
    const NAME: &'static str = "anthropic";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn handle(
        &mut self,
        method: &str,
        params: &Value,
        _out: &mut Outbox,
    ) -> Result<Value, RpcError> {
        match method {
            "api.read" => self.api(params),
            "status.read" => self.status(params),
            _ => Err(RpcError::no_method(method)),
        }
    }

    fn notification(&mut self, method: &str, params: &Value, out: &mut Outbox) {
        if let Some(set) = key_changed(method, params) {
            self.api = None;
            out.event(KEY_EVENT, json!({ "set": set }));
        }
    }
}
