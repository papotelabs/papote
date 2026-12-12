//! The handlers, each called by the views on its own so a failure of one never hides the others
//! (the protocol, MCP's handshake and the settings are `papote-plugin-sdk`'s). The plugin lends no
//! tool.
//! - `cli.inspect { refresh? }`: the core's `claude.status` (`refresh: true` runs the provider's
//!   Detect first, about 10 s), answering `{ cli }`. Nothing else slow is done in the same call.
//! - `quota.read`: the core's `claude.status`, answering `{ plan }` (`null` before any turn).
//! - `status.read { fresh? }`: the status page, answering `{ status, readAt }`; an answer read
//!   less than a minute ago is shared, unless `fresh`.
//! - `settings.read`: `{ refreshMinutes }`, also sent as the event `settings` when it changes.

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
    /// `papote:plugin/claude`.`status`: the core's answer as JSON text, or why not, as text.
    fn claude_status(&mut self, params: &str) -> Result<String, String>;
    /// A GET over `wasi:http`: the HTTP status and at most `max` bytes of the body.
    fn get(&mut self, url: &str, max: usize) -> Result<(u16, Vec<u8>), String>;
    /// Milliseconds since the Unix epoch.
    fn now_ms(&mut self) -> u64;
}

pub struct Claude {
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

impl Claude {
    pub fn new(host: Box<dyn Host>) -> Self {
        Claude {
            host,
            refresh_minutes: REFRESH_DEFAULT,
            settings_known: false,
            shared: None,
        }
    }

    fn cli(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["refresh"]).map_err(RpcError::invalid_params)?;
        let refresh = args.flag("refresh").map_err(RpcError::invalid_params)?;
        Ok(json!({ "cli": self.core_status(refresh)?["cli"] }))
    }

    fn quota(&mut self, params: &Value) -> Result<Value, RpcError> {
        Args::new(params)
            .only(&[])
            .map_err(RpcError::invalid_params)?;
        Ok(json!({ "plan": self.core_status(false)?["plan"] }))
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
            return Err(format!("status.claude.com answered HTTP {code}").into());
        }
        let status = service_status::parse(&body)?;
        self.shared = Some((now, status.clone()));
        Ok(json!({ "status": status, "readAt": now }))
    }

    /// The core's `claude.status`, parsed; its refusal as the core's words.
    fn core_status(&mut self, refresh: bool) -> Result<Value, RpcError> {
        let params = if refresh {
            json!({ "refresh": true })
        } else {
            json!({})
        };
        let answer = self.host.claude_status(&params.to_string())?;
        let status: Value =
            serde_json::from_str(&answer).map_err(|e| format!("Papote answered no JSON ({e})"))?;
        if !status["cli"].is_object() {
            return Err("Papote's answer has no Claude Code detection".into());
        }
        // `plan` is `null` before any turn, but the key is there: its absence is not "no turn yet".
        if status.get("plan").is_none() {
            return Err("Papote's answer has no plan field".into());
        }
        Ok(status)
    }
}

impl papote_plugin_sdk::Plugin for Claude {
    const NAME: &'static str = "claude";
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
            "cli.inspect" => self.cli(params),
            "quota.read" => self.quota(params),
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
