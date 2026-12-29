//! The handlers, each called by the views on its own so a failure of one never hides the others
//! (the protocol, MCP's handshake and the settings are `papote-plugin-sdk`'s). The plugin lends no
//! tool.
//! - `cli.inspect { refresh? }`: `{ cli }`, from `gemini --version`, run only when the program is
//!   ready for the plugin (else `cli.state` says `missing`, `notGranted` or `blocked`, and nothing
//!   runs); the answer is kept while `programs::state` (asked at each call, it runs nothing) stays
//!   the same, and made anew when it changes or on `refresh: true`.
//! - `auth.read`: `{ auth }`, from the files of `~/.gemini` (auth.rs), read at each call.
//! - `status.read { fresh? }`: the Google Cloud status feed, answering `{ status, readAt }`; an
//!   answer read less than a minute ago is shared, unless `fresh`.
//! - `settings.read`: `{ refreshMinutes }`, also sent as the event `settings` when it changes.
//!
//! The status feed, its answer's sharing, the setting and the kept detection are
//! `papote-cli-provider-plugin`'s.

use crate::auth;
use crate::cli::{CLI, PROGRAM};
use crate::service_status::PAGE;
use papote_cli_provider_plugin::{KeptCli, RefreshSetting, StatusCache, Web};
use papote_plugin_sdk::programs::{ProgramState, Request, RunError, RunOutput};
use papote_plugin_sdk::{Args, Outbox, RpcError};
use serde_json::{Value, json};

/// The Gemini CLI's folder in the component: `${home}/.gemini`, granted read-only.
pub const CONFIG_DIR: &str = "/roots/.gemini";
/// The most of one of its files read: they are a few KB.
pub const MAX_FILE: u64 = 256 * 1024;

/// What the plugin asks of Papote and the disk: the component's imports, or a test's stand-in.
pub trait Host {
    /// How a program stands for the plugin (`programs::state`): nobody is asked, nothing runs.
    fn program_state(&mut self, name: &str) -> ProgramState;
    /// Runs a granted program to its end (`papote:process`.`run`).
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError>;
    /// A file of `~/.gemini` by name, at most `max` bytes; `None` when it is not there.
    fn read(&mut self, name: &str, max: u64) -> Result<Option<Vec<u8>>, String>;
    /// Whether a file of `~/.gemini` is there, without reading it.
    fn is_file(&mut self, name: &str) -> Result<bool, String>;
}

pub struct Gemini {
    host: Box<dyn Host>,
    web: Box<dyn Web>,
    refresh: RefreshSetting,
    status: StatusCache,
    /// The last `gemini --version` answer, kept while the program's state stays the one it was
    /// made with.
    cli: KeptCli,
}

impl Gemini {
    pub fn new(host: Box<dyn Host>, web: Box<dyn Web>) -> Self {
        Gemini {
            host,
            web,
            refresh: RefreshSetting::default(),
            status: StatusCache::default(),
            cli: KeptCli::new(&CLI),
        }
    }

    fn cli(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["refresh"]).map_err(RpcError::invalid_params)?;
        let refresh = args.flag("refresh").map_err(RpcError::invalid_params)?;
        let host = &mut self.host;
        let state = host.program_state(PROGRAM);
        let known = self.cli.answer(
            state,
            refresh,
            |request| host.run(request),
            self.web.now_ms(),
        );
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
}

impl papote_plugin_sdk::Plugin for Gemini {
    const NAME: &'static str = "gemini";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SETTINGS: bool = true;

    fn settings(&mut self, values: &Value, out: &mut Outbox) {
        self.refresh.apply(values, out);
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
            "status.read" => self.status.read(params, self.web.as_mut(), &PAGE),
            "settings.read" => self.refresh.read(params),
            _ => Err(RpcError::no_method(method)),
        }
    }
}
