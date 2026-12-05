//! rust-analyzer as a [`Server`] of `papote-plugin-common`: how it is found and started on the
//! workspace's Cargo project, its configuration, and what sets it apart from other servers (it
//! pulls its configuration, and reports its status with `experimental/serverStatus`). The LSP
//! session itself is the common crate's.

use papote_plugin_common::server::Server;
pub use papote_plugin_common::session::{Failure, Progress};
use papote_plugin_sdk::programs::Request;
use serde_json::{Value, json};

use crate::host::Host;
use crate::paths::{self, WORKSPACE};

/// The session with rust-analyzer.
pub type Session = papote_plugin_common::session::Session<RustAnalyzer>;

/// rust-analyzer.
pub struct RustAnalyzer;

impl Server for RustAnalyzer {
    const NAME: &'static str = "rust-analyzer";
    const BUSY: &'static str = "indexing or checking";
    const PLUGIN: &'static str = "Rust";
    const CONFIG_SECTION: Option<&'static str> = Some("rust-analyzer");
    const SERVER_STATUS: bool = true;

    fn start(host: &mut dyn Host, settings: &Value) -> Result<Session, String> {
        start(host, settings)
    }

    fn config_of(settings: &Value) -> Value {
        config_of(settings)
    }

    fn workspace_capabilities() -> Value {
        json!({ "configuration": true, "workspaceFolders": true, "didChangeConfiguration": { "dynamicRegistration": false } })
    }

    fn language_id(_path: &str) -> Result<&'static str, String> {
        Ok("rust")
    }

    fn is_source(path: &str) -> bool {
        path.ends_with(".rs")
    }
}

/// rust-analyzer's configuration from the plugin's settings: the `initializationOptions`, and
/// the answer to `workspace/configuration`.
///
/// Opening a `.rs` file starts rust-analyzer, so a cloned repository's build scripts and proc
/// macros would run as the person on open: they, and `cargo check` on save (which builds and runs
/// them too), stay off until the person turns on `trustBuildScripts`, a `sensitive` setting that a
/// repository's settings file cannot turn on by itself.
pub fn config_of(settings: &Value) -> Value {
    let trusted = settings.get("trustBuildScripts").and_then(Value::as_bool).unwrap_or(false);
    let check = trusted && settings.get("checkOnSave").and_then(Value::as_bool).unwrap_or(true);
    let separate = settings.get("separateTarget").and_then(Value::as_bool).unwrap_or(true);
    json!({
        "checkOnSave": check,
        "cargo": { "targetDir": separate, "buildScripts": { "enable": trusted } },
        "procMacro": { "enable": trusted },
        // The client watches no file: rust-analyzer watches the disk itself.
        "files": { "watcher": "server" },
    })
}

/// Finds the workspace's Cargo project and starts rust-analyzer on it, initialised.
pub fn start(host: &mut dyn Host, settings: &Value) -> Result<Session, String> {
    if !host.exists("Cargo.toml") {
        return Err("This workspace has no Cargo.toml at its top: the Rust plugin needs one (a Cargo project or workspace).".to_owned());
    }
    let locate = Request::new("cargo", ["locate-project", "--message-format", "plain"]).cwd(WORKSPACE).timeout_ms(30_000);
    let output = host.run(&locate).map_err(|error| error.sentence("cargo", "rust", WORKSPACE))?;
    if output.exit_code != Some(0) {
        return Err(cargo_failed(&String::from_utf8_lossy(&output.stderr)));
    }
    let root = paths::root_of_manifest(&String::from_utf8_lossy(&output.stdout))?;
    Session::launch(host, &[], "rust", root, config_of(settings))
}

/// What to say when `cargo locate-project` failed: a rustup without its home says so plainly.
fn cargo_failed(stderr: &str) -> String {
    let stderr = stderr.trim();
    if stderr.contains("rustup") || stderr.contains("toolchain") {
        return format!(
            "cargo could not find a Rust toolchain ({stderr}). The plugin gives cargo your RUSTUP_HOME and CARGO_HOME \
             (~/.rustup and ~/.cargo unless you set them): install a toolchain there (`rustup default stable`), or, if the \
             plugin was added before it asked for them, confirm its new permissions in Settings › Plugins."
        );
    }
    format!("cargo locate-project failed: {stderr}")
}
