//! The Runner plugin's backend (wiki: Runner plugin, build step 4): a thin WebAssembly component
//! on `papote-plugin-sdk`. The runs are the core's (`papote-runs`, the `run.*` family, Decision
//! 1); the plugin keeps the workspace's scripts in `.papote/runner/runner.json` ([`file`],
//! [`script`], split with no shell by [`split`]), the person's approvals in its data folder
//! ([`approval`]: the digest that gates every start), forwards the Runner tab's calls
//! ([`plugin`]), and pumps each run's log from the core's ring into a stored log ([`pump`],
//! [`stored`]) and the history ([`history`]), which the tab reads, with a failed run's last
//! error lines from [`tail`]), and lends agents ten tools ([`tools`]; `plugin_tools.rs`,
//! `plugin_read.rs`, `plugin_allow.rs`), only `allow_script` approving a script (judged by the
//! approval level at each call), their log text fenced by [`logtext`]. An
//! agent's start of a script marked `worktree` runs in the agent's own folder ([`worktree`]). Its
//! grant, as `plugin.json`'s `permissions` items: `capability:run`, `capability:run.person` and
//! `files.write:${workspace}/.papote/runner`; no program, network or secret of its own.
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is
//! compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod approval;
pub mod core;
pub mod file;
pub mod history;
pub mod logtext;
pub mod pieces;
pub mod plugin;
pub mod pump;
pub mod script;
pub mod split;
pub mod stored;
pub mod tail;
pub mod tools;
pub mod worktree;

#[cfg(test)]
mod testing;

use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use plugin::Runner;
use serde_json::Value;

/// The folder `runner.json` is in, inside the component: the `files.write` grant.
pub const SCRIPTS_DIR: &str = "/workspace/.papote/runner";
/// The data folder's name inside the component.
pub const DATA: &str = "/data";

impl Plugin for Runner {
    const NAME: &'static str = "runner";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SETTINGS: bool = true;

    fn tools(&self) -> Value {
        tools::listed()
    }

    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        Ok(self.tool(call, out))
    }

    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        Runner::handle(self, method, params, out)
    }

    fn settings(&mut self, values: &Value, out: &mut Outbox) {
        Runner::settings(self, values, out);
    }

    fn timer(&mut self, id: &str, out: &mut Outbox) {
        if id == pump::TIMER {
            self.tick(out);
        }
    }
}

#[cfg(target_arch = "wasm32")]
papote_plugin_sdk::export_plugin!(Runner => Runner::new(Box::new(core::Runner), SCRIPTS_DIR, DATA).in_folder(approval::folder_identity(SCRIPTS_DIR)));
