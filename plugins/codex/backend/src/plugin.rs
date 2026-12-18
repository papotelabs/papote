//! The handlers, each called by the views on its own so a failure of one never hides the other
//! (the protocol, MCP's handshake and the settings are `papote-plugin-sdk`'s). The plugin lends no
//! tool.
//! - `cli.inspect { refresh? }`: `codex --version`, answering `{ cli }`. It is run once and its
//!   answer kept; `refresh: true` (Look again) runs it again.
//! - `status.read { fresh? }`: the status page, answering `{ status, readAt }`; an answer read
//!   less than a minute ago is shared, unless `fresh`.
//! - `settings.read`: `{ refreshMinutes }`, also sent as the event `settings` when it changes.

use crate::cli;
use crate::service_status::{self, MAX_BODY, SUMMARY_URL};
use papote_plugin_sdk::programs::{Request, RunError, RunOutput};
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
    /// A granted program run to its end through `papote:process`.
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError>;
    /// A GET over `wasi:http`: the HTTP status and at most `max` bytes of the body.
    fn get(&mut self, url: &str, max: usize) -> Result<(u16, Vec<u8>), String>;
    /// Milliseconds since the Unix epoch.
    fn now_ms(&mut self) -> u64;
}

pub struct Codex {
    host: Box<dyn Host>,
    refresh_minutes: u64,
    settings_known: bool,
    /// The last detection, kept until Look again.
    cli: Option<Value>,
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

impl Codex {
    pub fn new(host: Box<dyn Host>) -> Self {
        Codex {
            host,
            refresh_minutes: REFRESH_DEFAULT,
            settings_known: false,
            cli: None,
            shared: None,
        }
    }

    fn cli(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["refresh"]).map_err(RpcError::invalid_params)?;
        let refresh = args.flag("refresh").map_err(RpcError::invalid_params)?;
        let cli = match (&self.cli, refresh) {
            (Some(kept), false) => kept.clone(),
            _ => {
                let run = self.host.run(&cli::version_request());
                if let Err(e) = &run {
                    eprintln!("codex: codex --version did not run: {e}");
                }
                let found = cli::inspect(run, self.host.now_ms());
                self.cli = Some(found.clone());
                found
            }
        };
        Ok(json!({ "cli": cli }))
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

impl papote_plugin_sdk::Plugin for Codex {
    const NAME: &'static str = "codex";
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
