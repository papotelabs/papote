//! The handlers, each called by the views on its own so a failure of one never hides the others
//! (the protocol, MCP's handshake and the settings are `papote-plugin-sdk`'s). The plugin lends no
//! tool.
//! - `cli.inspect { refresh? }`: `{ cli }`, from `gemini --version`; the answer is kept and
//!   given again until `refresh: true` (Look again) runs the program anew.
//! - `auth.read`: `{ auth }`, from the files of `~/.gemini` (auth.rs), read at each call.
//! - `status.read { fresh? }`: the Google Cloud status feed, answering `{ status, readAt }`; an
//!   answer read less than a minute ago is shared, unless `fresh`.
//! - `settings.read`: `{ refreshMinutes }`, also sent as the event `settings` when it changes.

use crate::auth;
use crate::cli::{self, PROGRAM, VERSION_TIMEOUT_MS};
use crate::service_status::{self, FEED_URL, MAX_BODY};
use papote_plugin_sdk::programs::{Request, RunError, RunOutput};
use papote_plugin_sdk::{Args, Outbox, RpcError};
use serde_json::{Value, json};

/// The Gemini CLI's folder in the component: `${home}/.gemini`, granted read-only.
pub const CONFIG_DIR: &str = "/roots/.gemini";
/// The most of one of its files read: they are a few KB.
pub const MAX_FILE: u64 = 256 * 1024;
/// How long a read of the status feed is shared between the views, in milliseconds.
pub const SHARE_MS: u64 = 60_000;
/// `statusRefreshMinutes`: its default and range (plugin.json says the same).
pub const REFRESH_DEFAULT: u64 = 5;
pub const REFRESH_MIN: u64 = 1;
pub const REFRESH_MAX: u64 = 60;
const REFRESH_RANGE: std::ops::RangeInclusive<u64> = REFRESH_MIN..=REFRESH_MAX;

/// The one budget of the status feed's request, connecting and reading included: under the
/// handler's 15 s.
pub const GET_TOTAL: std::time::Duration = std::time::Duration::from_secs(12);

/// What the plugin asks of Papote, the disk and the network: the component's imports, or a
/// test's stand-in.
pub trait Host {
    /// Runs a granted program to its end (`papote:process`.`run`).
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError>;
    /// A file of `~/.gemini` by name, at most `max` bytes; `None` when it is not there.
    fn read(&mut self, name: &str, max: u64) -> Result<Option<Vec<u8>>, String>;
    /// Whether a file of `~/.gemini` is there, without reading it.
    fn is_file(&mut self, name: &str) -> Result<bool, String>;
    /// A GET over `wasi:http`: the HTTP status and at most `max` bytes of the body.
    fn get(&mut self, url: &str, max: usize) -> Result<(u16, Vec<u8>), String>;
    /// Milliseconds since the Unix epoch.
    fn now_ms(&mut self) -> u64;
}

pub struct Gemini {
    host: Box<dyn Host>,
    refresh_minutes: u64,
    settings_known: bool,
    /// The last status feed answer and when it was read.
    shared: Option<(u64, Value)>,
    /// The last `gemini --version` answer.
    cli: Option<Value>,
}

/// `statusRefreshMinutes` from the settings object: an integer in range, else the default.
pub fn refresh_minutes(settings: &Value) -> u64 {
    settings["statusRefreshMinutes"]
        .as_u64()
        .filter(|m| REFRESH_RANGE.contains(m))
        .unwrap_or(REFRESH_DEFAULT)
}

impl Gemini {
    pub fn new(host: Box<dyn Host>) -> Self {
        Gemini {
            host,
            refresh_minutes: REFRESH_DEFAULT,
            settings_known: false,
            shared: None,
            cli: None,
        }
    }

    fn cli(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["refresh"]).map_err(RpcError::invalid_params)?;
        let refresh = args.flag("refresh").map_err(RpcError::invalid_params)?;
        let known = match self.cli.take() {
            Some(cli) if !refresh => cli,
            _ => {
                let request = Request::new(PROGRAM, ["--version"]).timeout_ms(VERSION_TIMEOUT_MS);
                let run = self.host.run(&request);
                cli::inspect(run, self.host.now_ms())
            }
        };
        self.cli = Some(known.clone());
        Ok(json!({ "cli": known }))
    }

    fn auth(&mut self, params: &Value) -> Result<Value, RpcError> {
        Args::new(params)
            .only(&[])
            .map_err(RpcError::invalid_params)?;
        let settings = self.host.read("settings.json", MAX_FILE)?;
        let accounts = self.host.read("google_accounts.json", MAX_FILE)?;
        let env = self.host.read(".env", MAX_FILE)?;
        let cached = self.host.is_file("oauth_creds.json")?;
        let auth = auth::read(
            settings.as_deref(),
            accounts.as_deref(),
            env.as_deref(),
            cached,
        );
        Ok(json!({ "auth": auth }))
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
        let (code, body) = self.host.get(FEED_URL, MAX_BODY)?;
        if code != 200 {
            return Err(format!("status.cloud.google.com answered HTTP {code}").into());
        }
        let status = service_status::parse(&body)?;
        self.shared = Some((now, status.clone()));
        Ok(json!({ "status": status, "readAt": now }))
    }
}

impl papote_plugin_sdk::Plugin for Gemini {
    const NAME: &'static str = "gemini";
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
            "auth.read" => self.auth(params),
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
