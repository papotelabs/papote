//! The handlers, each called by the views on its own so a failure of one never hides the others
//! (the protocol, MCP's handshake and the settings are `papote-plugin-sdk`'s). The plugin lends no
//! tool.
//! - `cli.inspect { refresh? }`: the core's `claude.status` (`refresh: true` runs the provider's
//!   Detect first, about 10 s), answering `{ cli, planPending? }`. Nothing else slow is done in
//!   the same call.
//! - `quota.read`: the core's `claude.status`, answering `{ plan, planPending? }` (`plan` `null`
//!   before any turn). `planPending: true`, the core's, while its reading of the plan still runs:
//!   the core answers at once with the last known plan while it reads in the background, and
//!   waits, bounded, only when none is known. Asking again joins the reading (the views ask about
//!   a second apart at first, views/pending.ts). Left out otherwise.
//! - `status.read { fresh? }`: the status page, answering `{ status, readAt }`; an answer read
//!   less than a minute ago is shared, unless `fresh`.
//! - `settings.read`: `{ refreshMinutes }`, also sent as the event `settings` when it changes.
//!
//! The status page, its answer's sharing and the setting are `papote-cli-provider-plugin`'s.

use crate::service_status::PAGE;
use papote_cli_provider_plugin::{RefreshSetting, StatusCache, Web};
use papote_plugin_sdk::{Args, Outbox, RpcError};
use serde_json::{Value, json};

/// What the plugin asks of Papote: the component's import, or a test's stand-in.
pub trait Host {
    /// `papote:plugin/claude`.`status`: the core's answer as JSON text, or why not, as text.
    fn claude_status(&mut self, params: &str) -> Result<String, String>;
}

pub struct Claude {
    host: Box<dyn Host>,
    web: Box<dyn Web>,
    refresh: RefreshSetting,
    status: StatusCache,
}

impl Claude {
    pub fn new(host: Box<dyn Host>, web: Box<dyn Web>) -> Self {
        Claude {
            host,
            web,
            refresh: RefreshSetting::default(),
            status: StatusCache::default(),
        }
    }

    fn cli(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["refresh"]).map_err(RpcError::invalid_params)?;
        let refresh = args.flag("refresh").map_err(RpcError::invalid_params)?;
        let status = self.core_status(refresh)?;
        Ok(with_pending(json!({ "cli": status["cli"] }), &status))
    }

    fn quota(&mut self, params: &Value) -> Result<Value, RpcError> {
        Args::new(params)
            .only(&[])
            .map_err(RpcError::invalid_params)?;
        let status = self.core_status(false)?;
        Ok(with_pending(json!({ "plan": status["plan"] }), &status))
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

/// `answer` with the core's `planPending: true` when a reading of the plan still runs; left out
/// otherwise, as the core leaves it out (a value that is not `true` included).
fn with_pending(mut answer: Value, status: &Value) -> Value {
    if status.get("planPending") == Some(&Value::Bool(true)) {
        answer["planPending"] = Value::Bool(true);
    }
    answer
}

impl papote_plugin_sdk::Plugin for Claude {
    const NAME: &'static str = "claude";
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
            "quota.read" => self.quota(params),
            "status.read" => self.status.read(params, self.web.as_mut(), &PAGE),
            "settings.read" => self.refresh.read(params),
            _ => Err(RpcError::no_method(method)),
        }
    }
}
