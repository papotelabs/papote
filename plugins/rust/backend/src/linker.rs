//! The linker outside Windows (wiki: Rust plugin › The agent's tools). A plugin's program gets a
//! `PATH` of the folders of its granted programs only (papote-core's `program_env`), such as
//! `~/.cargo/bin`, so rustc, which links build scripts, proc macros and tests with `cc` found on
//! the `PATH`, says "linker `cc` not found" on Linux and macOS. Windows' rustc finds its linker
//! without the `PATH` (`cargo.rs` adds what it needs there).
//!
//! So cargo is given the system's C compiler by its absolute path, [`CC`], and gcc the folder to
//! find its own `ld` and `as` in (`COMPILER_PATH`, which gcc and clang read for their
//! subprograms; Ubuntu keeps `ld` in `/usr/bin` only, where gcc looks it up on the `PATH`), both as
//! `--config` values: nothing else of `/usr/bin` reaches the `PATH`, and no permission is asked.
//! The linker is a `target.'cfg(all())'` one, so a linker the person or the project sets for a
//! target (`[target.x86_64-unknown-linux-gnu] linker`) wins over it; a `[target.'cfg(…)'] linker`
//! of theirs makes cargo refuse both ("several matching instances").
//!
//! `rust.build` and `rust.test` get them on every run outside Windows. rust-analyzer gets them, as
//! `cargo.extraArgs` (which it passes to the build scripts' run and to `cargo check`, never to
//! `cargo metadata`), only while the project is trusted: untrusted, it links nothing, and its
//! configuration, its variables and its `PATH` stay as they were ([`crate::trust`]).

use serde_json::{Value, json};

/// The system's C compiler, as Debian, Ubuntu, Fedora, Arch and macOS install it.
pub const CC: &str = "/usr/bin/cc";
/// Its folder, where gcc finds `ld` and `as`.
const CC_FOLDER: &str = "/usr/bin";

/// The `--config` arguments that give cargo the linker; none on a Windows host, whose project
/// root is a drive path (`paths::is_windows_path`).
pub fn cargo_args(windows: bool) -> Vec<String> {
    if windows {
        return Vec::new();
    }
    [format!("target.'cfg(all())'.linker='{CC}'"), format!("env.COMPILER_PATH='{CC_FOLDER}'")]
        .into_iter()
        .flat_map(|value| ["--config".to_owned(), value])
        .collect()
}

/// What a trusted session pins of rust-analyzer's configuration: [`cargo_args`] as its
/// `cargo.extraArgs`, kept over the plugin's settings for the session's life; `Null` (nothing)
/// on Windows.
pub fn analyzer_config(windows: bool) -> Value {
    let args = cargo_args(windows);
    if args.is_empty() {
        return Value::Null;
    }
    json!({ "cargo": { "extraArgs": args } })
}
