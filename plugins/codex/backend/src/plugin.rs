//! The handlers, each called by the views on its own so a failure of one never hides the other
//! (the protocol, MCP's handshake and the settings are `papote-plugin-sdk`'s). The plugin lends no
//! tool.
//! - `cli.inspect { refresh? }`: `codex --version`, answering `{ cli }`. It is run only when the
//!   program is ready for the plugin (else `cli.state` says `missing` or `notGranted`, and nothing
//!   runs), once, and its answer kept; `refresh: true` (Refresh) detects again.
//! - `status.read { fresh? }`: the status page, answering `{ status, readAt }`; an answer read
//!   less than a minute ago is shared, unless `fresh`.
//! - `settings.read`: `{ refreshMinutes }`, also sent as the event `settings` when it changes.
//!
//! The status page, its answer's sharing and the setting are `papote-cli-provider-plugin`'s.

use crate::cli::{CLI, PROGRAM};
use crate::service_status::PAGE;
use papote_cli_provider_plugin::{RefreshSetting, StatusCache, Web};
use papote_plugin_sdk::programs::{ProgramState, Request, RunError, RunOutput};
use papote_plugin_sdk::{Args, Outbox, RpcError};
use serde_json::{Value, json};

/// What the plugin asks of Papote: the component's import, or a test's stand-in.
pub trait Host {
    /// How a program stands for the plugin (`programs::state`): nobody is asked, nothing runs.
    fn program_state(&mut self, name: &str) -> ProgramState;
    /// A granted program run to its end through `papote:process`.
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError>;
}

pub struct Codex {
    host: Box<dyn Host>,
    web: Box<dyn Web>,
    refresh: RefreshSetting,
    /// The last detection, kept until a Refresh.
    cli: Option<Value>,
    status: StatusCache,
}

impl Codex {
    pub fn new(host: Box<dyn Host>, web: Box<dyn Web>) -> Self {
        Codex {
            host,
            web,
            refresh: RefreshSetting::default(),
            cli: None,
            status: StatusCache::default(),
        }
    }

    fn cli(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["refresh"]).map_err(RpcError::invalid_params)?;
        let refresh = args.flag("refresh").map_err(RpcError::invalid_params)?;
        let cli = match (&self.cli, refresh) {
            (Some(kept), false) => kept.clone(),
            _ => {
                let host = &mut self.host;
                let state = host.program_state(PROGRAM);
                let run = |request: &Request| {
                    host.run(request)
                        .inspect_err(|e| eprintln!("codex: codex --version did not run: {e}"))
                };
                let found = CLI.detect(state, run, self.web.now_ms());
                self.cli = Some(found.clone());
                found
            }
        };
        Ok(json!({ "cli": cli }))
    }
}

impl papote_plugin_sdk::Plugin for Codex {
    const NAME: &'static str = "codex";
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
            "status.read" => self.status.read(params, self.web.as_mut(), &PAGE),
            "settings.read" => self.refresh.read(params),
            _ => Err(RpcError::no_method(method)),
        }
    }
}
