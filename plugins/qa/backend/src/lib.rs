//! The QA plugin's backend, a WebAssembly component of the `papote:plugin@0.1.0` world
//! (crates/papote-plugin-runner/wit/plugin.wit), built on `papote-plugin-sdk`: the SDK speaks the
//! protocol and exports the component, [`plugin::Qa`] holds the handlers and tools.
//!
//! It is a scenario runner. It keeps, in the workspace under `.papote/qa/` (`/workspace/.papote/qa`
//! in the component, `files.write`): the scenarios ([`scenario`], one Markdown file each), the
//! findings, the ignored ones and one folder per run. An agent working in its own Git worktree
//! keeps its scenarios in that worktree's `.papote/qa/scenarios/` instead ([`worktree`], reached
//! under `files.write:${workspace}/.papote/work`); its runs stay in the main checkout's. The tab creates a pending run of a scenario
//! and starts the agent `qa.tester` with the task [`prompt`] makes; the agent begins the run, reports
//! findings and ends it. The wire contract is `plugins/qa/shared/types.ts`. The handlers and the tools
//! are in [`plugin`]. The logic is in plain modules, tested natively (`cargo test`); only the
//! entry below is compiled for the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod batch_ops;
mod batch_read;
pub mod evidence;
mod evidence_check;
pub mod model;
mod ops;
pub mod paging;
pub mod plugin;
pub mod prompt;
pub mod prompt_batch;
mod run_ops;
pub mod run_watch;
pub mod runner_scripts;
pub mod scenario;
mod scenario_dir_ops;
pub mod scenario_dirs;
pub mod scenario_input;
mod scenario_ops;
mod scenario_store;
pub mod store;
pub mod worktree;

#[cfg(target_arch = "wasm32")]
mod host;

/// The QA folder inside the component.
pub const QA_DIR: &str = "/workspace/.papote/qa";

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

#[cfg(target_arch = "wasm32")]
papote_plugin_sdk::export_plugin!(plugin::Qa => plugin::Qa::new(
    store::Store::new(QA_DIR),
    plugin::Sources {
        now: Box::new(now_ms),
        finding_id: Box::new(|| papote_plugin_sdk::ids::new_id("f")),
        run_suffix: Box::new(|| {
            format!("{:04x}", papote_plugin_sdk::ids::random_u64() & 0xffff)
        }),
    },
)
.with_conversations(Box::new(host::HostConversations))
.with_slots(Box::new(host::HostSlots)));
