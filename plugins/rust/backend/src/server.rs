//! rust-analyzer as a [`Server`] of `papote-plugin-common`: how it is found and started on the
//! workspace's Cargo project, its configuration, and what sets it apart from other servers (it
//! pulls its configuration, and reports its status with `experimental/serverStatus`). The LSP
//! session itself is the common crate's.
//!
//! Neither `cargo locate-project` nor rust-analyzer runs in the workspace folder: cargo and the
//! rustup proxies read their configuration from the folder they run in, so both run in the
//! plugin's own, cargo given the manifest by path. While the project is not trusted
//! (`trustBuildScripts` off), the repository's toolchain and cargo files are read first and
//! refused when they would run a program ([`trust`](crate::trust)), and the runs get no compiler
//! wrapper (the empty `RUSTC_WRAPPER` and `RUSTC_WORKSPACE_WRAPPER`, the only values of them
//! Papote lets a plugin set). The toolchain read then is pinned in rust-analyzer's `cargo.extraEnv`
//! for the programs it runs in the project's folder, for the session's life: Papote refuses a
//! `RUSTUP_TOOLCHAIN` variable, whose value could make rustup download a toolchain or run one
//! from a folder. With `cargo.autoreload` pinned off, the project is loaded only after a fresh
//! check of those files ([`reload`]). A trusted project, outside Windows, has the linker pinned
//! instead, by its absolute path ([`linker`]): rust-analyzer's `PATH` holds no `cc`.

use std::time::Duration;

use papote_language_server_plugin::budget;
use papote_language_server_plugin::launch::{DATA, launch};
use papote_plugin_common::host::Host;
use papote_plugin_common::server::Server;
use papote_plugin_common::session::{Readiness, Session, pinned_over};
use papote_plugin_sdk::programs::{Request, RunError};
use serde_json::{Value, json};

use crate::linker;
use crate::paths;
use crate::reload;
use crate::trust::{self, Pins};

/// The longest `cargo locate-project` may take, when the call's budget leaves that much.
const LOCATE_TIMEOUT: Duration = Duration::from_secs(10);

/// rust-analyzer is not installed. A tool answers it whole; the Diagnostics panel, whose title
/// says so, shows it from "Install it" on (the shared `Watching` leaves out the first sentence).
/// It is looked for among the programs Detect recorded: hence Detect again, then the panel's Retry.
/// A rust-analyzer not granted or blocked is no missing one: its start fails with the SDK's sentence.
pub const NO_SERVER: &str = "rust-analyzer was not found. Install it with rustup: `rustup component add rust-analyzer`. \
     Then press Detect again under What it may touch in Settings › Plugins › Rust, then press Retry.";

/// rust-analyzer.
pub struct RustAnalyzer;

impl Server for RustAnalyzer {
    const NAME: &'static str = "rust-analyzer";
    const BUSY: &'static str = "indexing or checking";
    const PLUGIN: &'static str = "Rust";
    const CONFIG_SECTION: Option<&'static str> = Some("rust-analyzer");
    const SERVER_STATUS: bool = true;

    fn start(host: &mut dyn Host, settings: &Value) -> Result<Session<Self>, String> {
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

    fn tend(session: &mut Session<Self>, host: &dyn Host) -> Result<(), String> {
        reload::tend(session, host)
    }
}

/// Whether the person trusts the project's build scripts (`trustBuildScripts`, a `sensitive`
/// setting a repository's settings file cannot turn on by itself).
pub fn trusted(settings: &Value) -> bool {
    settings.get("trustBuildScripts").and_then(Value::as_bool).unwrap_or(false)
}

/// rust-analyzer's configuration from the plugin's settings: the `initializationOptions`, and
/// the answer to `workspace/configuration`.
///
/// Opening a `.rs` file starts rust-analyzer, so a cloned repository's build scripts and proc
/// macros would run as the person on open: they, and `cargo check` on save (which builds and runs
/// them too), stay off until the person turns on `trustBuildScripts`. Untrusted, cargo also runs
/// with no compiler wrapper, and rust-analyzer does not load the project again on its own when
/// `Cargo.toml` or `.cargo/config.toml` change: the plugin lets it, after [`trust::vet`] read them
/// again ([`reload`]).
pub fn config_of(settings: &Value) -> Value {
    let trusted = trusted(settings);
    let check = trusted && settings.get("checkOnSave").and_then(Value::as_bool).unwrap_or(true);
    let separate = settings.get("separateTarget").and_then(Value::as_bool).unwrap_or(true);
    let extra_env = if trusted { json!({}) } else { trust::extra_env() };
    json!({
        "checkOnSave": check,
        "cargo": { "targetDir": separate, "buildScripts": { "enable": trusted }, "autoreload": trusted, "extraEnv": extra_env },
        "procMacro": { "enable": trusted },
        // The client watches no file: rust-analyzer watches the disk itself.
        "files": { "watcher": "server" },
    })
}

/// Finds the workspace's Cargo project and starts rust-analyzer on it, initialised.
pub fn start(host: &mut dyn Host, settings: &Value) -> Result<Session<RustAnalyzer>, String> {
    if !host.exists("Cargo.toml") {
        return Err("This workspace has no Cargo.toml at its top: the Rust plugin needs one (a Cargo project or workspace).".to_owned());
    }
    let pins = if trusted(settings) { None } else { Some(trust::vet(host)?) };
    let pinned_env = pins.as_ref().map(Pins::env).unwrap_or_default();
    let mut locate = Request::new("cargo", ["locate-project", "--manifest-path", "${workspace}/Cargo.toml", "--message-format", "plain"])
        .timeout_ms(budget::step_ms(LOCATE_TIMEOUT));
    locate.env = pinned_env.clone();
    let output = host.run(&locate).map_err(|error| error.sentence("cargo", "Rust", DATA))?;
    if output.timed_out {
        return Err("cargo took too long to find the project (a toolchain being installed?): try again in a moment".to_owned());
    }
    if output.exit_code != Some(0) {
        return Err(cargo_failed(&String::from_utf8_lossy(&output.stderr)));
    }
    let root = paths::root_of_manifest(&String::from_utf8_lossy(&output.stdout))?;
    let mut server = Request::new("rust-analyzer", Vec::<String>::new());
    server.env = pinned_env;
    // Untrusted, nothing links: the pins alone. Trusted, outside Windows, the linker by its path.
    let pinned_config = pins.as_ref().map_or_else(|| linker::analyzer_config(paths::is_windows_path(&root)), Pins::config);
    let config = pinned_over(config_of(settings), &pinned_config);
    // The SDK's sentence for a program that is not found names no command: rust-analyzer's own does.
    let missing = RunError::ProgramMissing(String::new()).sentence("rust-analyzer", "Rust", DATA);
    let mut session = launch(host, server, "Rust", root, config).map_err(|reason| if reason == missing { NO_SERVER.to_owned() } else { reason })?;
    session.pin_config(pinned_config);
    if pins.is_some() {
        // Loaded only once the plugin checked the files again and let it reload (`reload`).
        session.set_readiness(Readiness::Loading(reload::LOADING.to_owned()));
    }
    Ok(session)
}

/// What to say when `cargo locate-project` failed: a rustup without its home says so plainly.
pub fn cargo_failed(stderr: &str) -> String {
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
