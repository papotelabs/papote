//! The handlers, each called by the views on its own so a failure of one never hides the others
//! (the protocol, MCP's handshake and the settings are `papote-plugin-sdk`'s). The plugin lends no
//! tool.
//! - `provider.inspect { refresh? }`: the OpenAI provider's row ([`crate::provider`]), answering
//!   `{ provider }` (`null` when Papote lists no OpenAI provider); `refresh` has Papote run its
//!   providers' Detect first.
//! - `status.read { fresh? }`: the status page, answering `{ status, readAt }`; an answer read
//!   less than a minute ago is shared, unless `fresh`.
//! - `settings.read`: `{ refreshMinutes }`, also sent as the event `settings` when it changes.

use crate::provider::{self, PROVIDER_ID};
use crate::service_status::{self, MAX_BODY, SUMMARY_URL};
use papote_plugin_sdk::{Args, Outbox, RpcError};
use serde_json::{Value, json};

/// How long a read of the status page is shared between the views, in milliseconds.
pub const SHARE_MS: u64 = 60_000;
/// `statusRefreshMinutes`: its default and range (plugin.json says the same).
pub const REFRESH_DEFAULT: u64 = 5;
/// The least and the most `statusRefreshMinutes` accepts.
pub const REFRESH_MIN: u64 = 1;
pub const REFRESH_MAX: u64 = 60;
const REFRESH_RANGE: std::ops::RangeInclusive<u64> = REFRESH_MIN..=REFRESH_MAX;

/// The one budget of the status page's request, connecting and reading included: under the
/// handler's 15 s.
pub const GET_TOTAL: std::time::Duration = std::time::Duration::from_secs(12);

/// What the plugin asks of Papote and the network: the component's imports, or a test's stand-in.
pub trait Host {
    /// The core's `providers.status` with `params` (`{ "id": "openai", "refresh"?: true }`): its
    /// answer as JSON text (`{ "provider": row | null }`), or why not.
    fn provider_status(&mut self, params: &str) -> Result<String, String>;
    /// A GET over `wasi:http`: the HTTP status and at most `max` bytes of the body.
    fn get(&mut self, url: &str, max: usize) -> Result<(u16, Vec<u8>), String>;
    /// Milliseconds since the Unix epoch.
    fn now_ms(&mut self) -> u64;
}

pub struct OpenAi {
    host: Box<dyn Host>,
    refresh_minutes: u64,
    settings_known: bool,
    /// The last status page answer and when it was read.
    shared: Option<(u64, Value)>,
}

/// `statusRefreshMinutes` from the settings object: an integer in range, else the default.
pub fn refresh_minutes(settings: &Value) -> u64 {
    settings["statusRefreshMinutes"]
        .as_u64()
        .filter(|m| REFRESH_RANGE.contains(m))
        .unwrap_or(REFRESH_DEFAULT)
}

impl OpenAi {
    pub fn new(host: Box<dyn Host>) -> Self {
        OpenAi {
            host,
            refresh_minutes: REFRESH_DEFAULT,
            settings_known: false,
            shared: None,
        }
    }

    fn provider(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["refresh"]).map_err(RpcError::invalid_params)?;
        let refresh = args.flag("refresh").map_err(RpcError::invalid_params)?;
        let ask = if refresh {
            json!({ "id": PROVIDER_ID, "refresh": true })
        } else {
            json!({ "id": PROVIDER_ID })
        };
        let answer = self.host.provider_status(&ask.to_string())?;
        let row = provider::parse(&answer)?;
        Ok(json!({ "provider": row }))
    }

    fn status(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["fresh"]).map_err(RpcError::invalid_params)?;
        let fresh = args.flag("fresh").map_err(RpcError::invalid_params)?;
        let now = self.host.now_ms();
        if !fresh
            && let Some((at, status)) = &self.shared
            && now.saturating_sub(*at) < SHARE_MS
        {
            return Ok(json!({ "status": status, "readAt": at }));
        }
        let (code, body) = self.host.get(SUMMARY_URL, MAX_BODY)?;
        if code != 200 {
            return Err(format!("status.openai.com answered HTTP {code}").into());
        }
        let status = service_status::parse(&body)?;
        self.shared = Some((now, status.clone()));
        Ok(json!({ "status": status, "readAt": now }))
    }
}

impl papote_plugin_sdk::Plugin for OpenAi {
    const NAME: &'static str = "openai";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SETTINGS: bool = true;

    fn settings(&mut self, values: &Value, out: &mut Outbox) {
        let before = self.refresh_minutes;
        self.refresh_minutes = refresh_minutes(values);
        if self.settings_known && before != self.refresh_minutes {
            out.event(
                "settings",
                json!({ "refreshMinutes": self.refresh_minutes }),
            );
        }
        self.settings_known = true;
    }

    fn handle(
        &mut self,
        method: &str,
        params: &Value,
        _out: &mut Outbox,
    ) -> Result<Value, RpcError> {
        match method {
            "provider.inspect" => self.provider(params),
            "status.read" => self.status(params),
            "settings.read" => {
                Args::new(params)
                    .only(&[])
                    .map_err(RpcError::invalid_params)?;
                Ok(json!({ "refreshMinutes": self.refresh_minutes }))
            }
            _ => Err(RpcError::no_method(method)),
        }
    }
}
