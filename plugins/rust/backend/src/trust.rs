//! What a repository can make cargo, rustup and rust-analyzer run, read before rust-analyzer
//! starts on a project whose build scripts are not trusted (wiki: Rust plugin › The server).
//!
//! Turning off build scripts, proc macros and `cargo check` is not enough: rust-analyzer still
//! runs `cargo metadata` and `rustc` in the project, and those obey files of the repository.
//! - `rust-toolchain.toml` / `rust-toolchain` choose the toolchain; a `path` makes rustup run the
//!   repository's own `cargo` and `rustc`.
//! - `.cargo/config.toml` / `.cargo/config` can name the compiler (`build.rustc`), a wrapper,
//!   flags that load a library into rustc (`rustflags`, `-Zcodegen-backend`), and variables for
//!   the programs cargo runs (`[env]`, `LD_PRELOAD`).
//! - `rust-analyzer.toml` overrides the client's settings (build scripts back on, an
//!   `overrideCommand`), and `rust-project.json` names a sysroot whose `rustc` it runs.
//!
//! So, untrusted, rust-analyzer starts only when those files hold nothing that runs a program:
//! a toolchain by its name, and a cargo configuration of the keys [`refused_keys`] allows. What
//! cargo reads above the workspace folder (its parents, `CARGO_HOME`) is the person's own.

use serde_json::{Value, json};

use papote_plugin_common::host::Host;

/// The toolchain files rustup reads, the legacy one first (rustup prefers it).
const TOOLCHAIN_FILES: [&str; 2] = ["rust-toolchain", "rust-toolchain.toml"];
/// cargo's configuration files in the project.
const CARGO_CONFIGS: [&str; 2] = [".cargo/config.toml", ".cargo/config"];
/// rust-analyzer's own project files, refused whole.
const ANALYZER_FILES: [&str; 2] = ["rust-analyzer.toml", "rust-project.json"];

/// What the untrusted start pins: the toolchain the repository names, if any.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pins {
    pub toolchain: Option<String>,
}

impl Pins {
    /// The variables of cargo's and rust-analyzer's runs: no compiler wrapper, whatever a
    /// configuration says, and the toolchain read now (`RUSTUP_TOOLCHAIN` wins over the files,
    /// so a file changed later does not choose another).
    pub fn env(&self, with_toolchain: bool) -> Vec<(String, String)> {
        let mut env = vec![("RUSTC_WRAPPER".to_owned(), String::new()), ("RUSTC_WORKSPACE_WRAPPER".to_owned(), String::new())];
        if let Some(toolchain) = self.toolchain.as_ref().filter(|_| with_toolchain) {
            env.push(("RUSTUP_TOOLCHAIN".to_owned(), toolchain.clone()));
        }
        env
    }
}

/// The wrappers turned off, as rust-analyzer's `cargo.extraEnv`.
pub fn extra_env() -> Value {
    json!({ "RUSTC_WRAPPER": "", "RUSTC_WORKSPACE_WRAPPER": "" })
}

/// Reads the workspace's toolchain, cargo and rust-analyzer files; `Err` says, for the agent and
/// the editor, which one would run a program and how to allow it.
pub fn vet(host: &dyn Host) -> Result<Pins, String> {
    if let Some(file) = ANALYZER_FILES.iter().find(|file| host.exists(file)) {
        return Err(refusal(file, "sets rust-analyzer's own commands and settings"));
    }
    let mut pins = Pins::default();
    for file in TOOLCHAIN_FILES.iter().filter(|file| host.exists(file)) {
        let channel = toolchain(&host.read(file)?).map_err(|why| refusal(file, &why))?;
        pins.toolchain = pins.toolchain.or(channel);
    }
    for file in CARGO_CONFIGS.iter().filter(|file| host.exists(file)) {
        let config = host.read(file)?.parse::<toml::Table>().map_err(|error| refusal(file, &format!("cannot be read ({error})")))?;
        let refused = refused_keys(&config);
        if !refused.is_empty() {
            return Err(refusal(file, &format!("sets {}", refused.join(", "))));
        }
    }
    Ok(pins)
}

fn refusal(file: &str, why: &str) -> String {
    format!(
        "rust-analyzer was not started: this project's {file} {why}, which can make cargo or rust-analyzer run a program of the \
         repository as you. If you trust this project, turn on \"Run this project's build scripts and proc macros\" in the Rust \
         plugin's settings."
    )
}

/// The channel a toolchain file names (`1.89.0`, `stable`, `nightly-2026-01-01`), or why it is
/// refused: a `path`, or a name that is not a plain toolchain name.
pub fn toolchain(text: &str) -> Result<Option<String>, String> {
    let channel = match text.parse::<toml::Table>() {
        Ok(file) => {
            let Some(table) = file.get("toolchain").and_then(toml::Value::as_table) else { return Ok(None) };
            if table.contains_key("path") {
                return Err("names a toolchain folder (`path`)".to_owned());
            }
            table.get("channel").and_then(toml::Value::as_str).map(str::to_owned)
        }
        // The legacy file: the name alone.
        Err(_) => Some(text.trim().to_owned()),
    };
    match channel {
        Some(name) if !is_plain_name(&name) => Err(format!("names the toolchain `{name}`, not a toolchain name")),
        channel => Ok(channel),
    }
}

/// A toolchain or target name: letters, digits, `.`, `_` and `-`; never a path.
fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// The keys of a cargo configuration that can make `cargo metadata` or `rustc` run a program or
/// load a library, or send cargo's traffic around Papote's proxy: everything but what is known
/// to be data. Dotted, as `build.rustc-wrapper`.
pub fn refused_keys(config: &toml::Table) -> Vec<String> {
    let mut refused = Vec::new();
    for (key, value) in config {
        refused.extend(refused_in(key, value));
    }
    refused
}

/// The entries of `value` when it is a table.
fn table_entries(value: &toml::Value) -> Vec<(String, toml::Value)> {
    value.as_table().map(|table| table.iter().map(|(k, v)| (k.clone(), v.clone())).collect::<Vec<_>>()).unwrap_or_default()
}

/// The refused keys under the configuration key `key`, dotted.
fn refused_in(key: &str, value: &toml::Value) -> Vec<String> {
    let keys = table_entries;
    let mut refused = Vec::new();
    {
        match key {
            "alias" | "term" | "cargo-new" | "future-incompat-report" | "profile" | "patch" | "resolver" | "source" | "paths" | "install" => {}
            "build" => {
                for (name, value) in keys(value) {
                    let data = matches!(name.as_str(), "target-dir" | "jobs" | "incremental" | "dep-info-basedir" | "pipelining")
                        || name == "target" && plain_targets(&value);
                    if !data {
                        refused.push(format!("build.{name}"));
                    }
                }
            }
            "target" => {
                for (triple, table) in keys(value) {
                    refused.extend(keys(&table).into_iter().filter(|(name, _)| name != "linker").map(|(name, _)| format!("target.{triple}.{name}")));
                }
            }
            "http" => {
                let data = ["timeout", "low-speed-limit", "multiplexing", "user-agent", "debug"];
                refused.extend(keys(value).into_iter().filter(|(name, _)| !data.contains(&name.as_str())).map(|(name, _)| format!("http.{name}")));
            }
            "net" => refused.extend(keys(value).into_iter().filter(|(name, _)| name == "git-fetch-with-cli").map(|(name, _)| format!("net.{name}"))),
            "registry" => {
                refused.extend(keys(value).into_iter().filter(|(name, _)| name.contains("credential-provider")).map(|(name, _)| format!("registry.{name}")))
            }
            "registries" => {
                for (registry, table) in keys(value) {
                    refused.extend(
                        keys(&table).into_iter().filter(|(name, _)| name == "credential-provider").map(|(name, _)| format!("registries.{registry}.{name}")),
                    );
                }
            }
            // `env`, `unstable`, `include`, `host`, `doc`, `credential-alias` and anything unknown.
            _ => refused.push(key.to_owned()),
        }
    }
    refused
}

/// `build.target` as target names (`x86_64-unknown-linux-gnu`), never a target file.
fn plain_targets(value: &toml::Value) -> bool {
    let plain = |value: &toml::Value| value.as_str().is_some_and(|name| is_plain_name(name) && !name.ends_with(".json"));
    match value.as_array() {
        Some(list) => list.iter().all(plain),
        None => plain(value),
    }
}
