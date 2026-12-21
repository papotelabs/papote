//! The QA plugin's backend, a WebAssembly component of the `papote:plugin@0.1.0` world
//! (crates/papote-plugin-runner/wit/plugin.wit), built on `papote-plugin-sdk`: the SDK speaks the
//! protocol and exports the component, [`plugin::Qa`] holds the handlers and tools.
//!
//! It keeps what a QA agent finds in the workspace, under `.papote/qa/` (`/workspace/.papote/qa`
//! in the component, `files.write`): the findings, the ignored ones and one folder per run. The
//! Run QA is an automation (`capability:automation`): [`automate`] lists it for the core, which
//! runs the plugin's agent `qa.tester` with the prompt [`prompt`] makes of the settings, and ends
//! the run the agent left open. The views' handlers and the tools are in [`plugin`]. The
//! logic is in plain modules, tested natively (`cargo test`); only the entry below is compiled for
//! the component. Never print to stdout: `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod automate;
#[cfg(target_arch = "wasm32")]
mod host;
pub mod model;
mod ops;
pub mod plugin;
pub mod prompt;
pub mod store;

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
.with_automations(Box::new(host::HostAutomations)));
