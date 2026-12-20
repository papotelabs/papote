//! The engine, and the component compiled once and kept in the compiled-code cache.
//!
//! Compiling a JavaScript plugin (StarlingMonkey, about 11 MiB) takes over a second; loading
//! its compiled code takes milliseconds (wiki: Plugin sandbox › What the prototypes changed).
//! The cache file is named by the SHA-256 of the component and the engine's compatibility hash
//! (the wasmtime version and its settings), so a changed component or a new runner compiles
//! again. The cache folder lies outside every pre-open ([`crate::config::prepare`]): code
//! loaded from it runs as the runner, so the plugin must never be able to write it.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context;
use sha2::{Digest, Sha256};
use wasmtime::component::{Component, HasSelf, Linker};
use wasmtime::{Config, Engine};

use crate::plugin::bindings::{self, PluginPre};
use crate::state::State;

/// How often the epoch ticks; deadlines are counted in ticks.
pub const TICK: Duration = Duration::from_millis(10);

/// The engine: component model, async host calls (the WASI host is async), and epoch
/// interruption for the time limits.
pub fn engine() -> anyhow::Result<Engine> {
    let mut config = Config::new();
    config
        .wasm_component_model(true)
        .async_support(true)
        .epoch_interruption(true);
    Engine::new(&config)
}

/// Loads the component at `wasm`: from the cache in `cache_dir` when it holds this component
/// compiled by this engine, else compiled now and written there. Blocking: call it off the
/// async runtime.
pub fn load(engine: &Engine, wasm: &Path, cache_dir: &Path) -> anyhow::Result<Component> {
    load_hashed(engine, wasm, cache_dir).map(|(component, _)| component)
}

/// As [`load`], with the SHA-256 (lowercase hex) of the bytes it loaded: read once, so the
/// digest is that of the code compiled even if the file changes meanwhile.
pub fn load_hashed(
    engine: &Engine,
    wasm: &Path,
    cache_dir: &Path,
) -> anyhow::Result<(Component, String)> {
    let (found, digest) = lookup(engine, wasm, cache_dir)?;
    let component = match found {
        Found::Cached(component) => component,
        Found::Missing { cached, bytes } => {
            let compiled = compile(engine, &bytes)?;
            if let Err(e) = write_cache(&cached, &compiled) {
                eprintln!("runner: cannot write the compiled cache: {e:#}");
            }
            // SAFETY: `compiled` was produced just now by this engine's `precompile_component`.
            #[allow(unsafe_code)] // reason: loading compiled code is unsafe in wasmtime's API.
            unsafe {
                Component::deserialize(engine, &compiled)?
            }
        }
    };
    Ok((component, digest))
}

/// Makes the cache in `cache_dir` hold the component at `wasm` compiled by this engine, and
/// returns the SHA-256 (lowercase hex) of the bytes compiled: the `--compile` mode. Unlike
/// [`load_hashed`], nothing is loaded: a cache file is named by the bytes' hash and this
/// engine's compatibility, so one that holds a compiled component is taken as this component
/// compiled, without being loaded to be checked (which maps and checks it, the work of a
/// start); a damaged one is compiled again by the start that cannot load it. A cache it cannot
/// write is an error, since holding it is the whole point. Blocking.
pub fn compile_to_cache(engine: &Engine, wasm: &Path, cache_dir: &Path) -> anyhow::Result<String> {
    let bytes = std::fs::read(wasm).with_context(|| format!("reading {}", wasm.display()))?;
    let digest = sha256_hex(&bytes);
    let cached = cache_dir.join(cache_name(engine, &digest));
    let held = cached.is_file()
        && matches!(
            Engine::detect_precompiled_file(&cached),
            Ok(Some(wasmtime::Precompiled::Component))
        );
    if !held {
        write_cache(&cached, &compile(engine, &bytes)?).context("writing the compiled cache")?;
    }
    Ok(digest)
}

/// What the cache holds for a component.
enum Found {
    /// Its compiled code, loaded.
    Cached(Component),
    /// Nothing usable: the component's `bytes`, to compile into `cached`.
    Missing { cached: PathBuf, bytes: Vec<u8> },
}

/// Reads the component at `wasm` once and looks for its compiled code in `cache_dir`; with
/// the SHA-256 of the bytes read.
fn lookup(engine: &Engine, wasm: &Path, cache_dir: &Path) -> anyhow::Result<(Found, String)> {
    let bytes = std::fs::read(wasm).with_context(|| format!("reading {}", wasm.display()))?;
    let digest = sha256_hex(&bytes);
    let cached = cache_dir.join(cache_name(engine, &digest));
    if cached.is_file() {
        // SAFETY: `cached` was written by `write_cache` from this engine's
        // `precompile_component`, of the very bytes whose hash names it, in a folder the plugin
        // cannot reach (checked at start); wasmtime checks the header and the engine
        // compatibility again and refuses a file that does not match.
        #[allow(unsafe_code)] // reason: loading compiled code is unsafe in wasmtime's API.
        let loaded = unsafe { Component::deserialize_file(engine, &cached) };
        match loaded {
            Ok(component) => return Ok((Found::Cached(component), digest)),
            Err(e) => eprintln!("runner: compiled cache unusable, compiling again: {e:#}"),
        }
    }
    Ok((Found::Missing { cached, bytes }, digest))
}

/// Compiles the component's `bytes` with this engine.
fn compile(engine: &Engine, bytes: &[u8]) -> anyhow::Result<Vec<u8>> {
    engine
        .precompile_component(bytes)
        .context("compiling the component")
}

/// The SHA-256 of `bytes`, lowercase hex.
fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `<sha-256 of the component>-<engine compatibility hash>.cwasm`, from the component's digest.
fn cache_name(engine: &Engine, digest: &str) -> String {
    let mut engine_hash = DefaultHasher::new();
    engine
        .precompile_compatibility_hash()
        .hash(&mut engine_hash);
    format!("{digest}-{:016x}.cwasm", engine_hash.finish())
}

/// Writes beside the target, then renames, so a reader never sees half a file; then prunes the
/// folder ([`prune`]).
fn write_cache(path: &Path, compiled: &[u8]) -> anyhow::Result<()> {
    let mut temp = PathBuf::from(path);
    temp.set_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&temp, compiled)?;
    std::fs::rename(&temp, path)?;
    for (file, e) in prune(path, STALE_TEMP) {
        eprintln!(
            "runner: cannot remove {} from the cache: {e}",
            file.display()
        );
    }
    Ok(())
}

/// How old a leftover `.tmp*` file must be before it is removed: another runner may be writing
/// a younger one now.
const STALE_TEMP: Duration = Duration::from_secs(5 * 60);

/// Removes from the folder of `keep` (one plugin's cache) the other `.cwasm` files, compiled
/// from an older component or by an older runner, and the `.tmp*` files older than
/// `stale_temp`, left by a runner that died while writing. Best effort: a file that cannot be
/// removed stays until the next write. Returns the failures worth logging: not those of a file
/// in use (on Windows, one another runner of the plugin, still on an older component, has
/// loaded), which are expected.
fn prune(keep: &Path, stale_temp: Duration) -> Vec<(PathBuf, std::io::Error)> {
    let mut failed = Vec::new();
    let (Some(dir), Some(kept)) = (keep.parent(), keep.file_name()) else {
        return failed;
    };
    let Ok(list) = std::fs::read_dir(dir) else {
        return failed;
    };
    for entry in list.flatten() {
        let name = entry.file_name();
        if name == kept || !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let path = entry.path();
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default();
        let remove = if ext == "cwasm" {
            true
        } else if ext.starts_with("tmp") {
            entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age >= stale_temp)
        } else {
            false
        };
        if remove
            && let Err(e) = std::fs::remove_file(&path)
            && !in_use(&e)
        {
            failed.push((path, e));
        }
    }
    failed
}

/// Whether removing a file failed because a process has it open or mapped: Windows refuses
/// that (access denied for a mapped file, a sharing violation, a user-mapped section); Unix
/// never does.
fn in_use(e: &std::io::Error) -> bool {
    /// `ERROR_ACCESS_DENIED`, `ERROR_SHARING_VIOLATION`, `ERROR_USER_MAPPED_FILE`.
    const IN_USE: [i32; 3] = [5, 32, 1224];
    cfg!(windows) && e.raw_os_error().is_some_and(|code| IN_USE.contains(&code))
}

/// Links WASI 0.2 (its filesystem watched, its name lookups gated by the live grant),
/// `wasi:http` and the `papote:plugin` imports, then checks the component's imports once; a
/// component importing anything else does not start.
pub fn link(engine: &Engine, component: &Component) -> anyhow::Result<PluginPre<State>> {
    let mut linker: Linker<State> = Linker::new(engine);
    wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;
    // `wasi:filesystem` watched: each open and refusal is reported (`crate::files`).
    crate::files::add_to_linker(&mut linker)?;
    // Name lookups only while a `tcp://` grant is live (`crate::lookups`).
    crate::lookups::add_to_linker(&mut linker)?;
    // Every request is checked against the grant (`State::send_request`, `crate::network`).
    wasmtime_wasi_http::add_only_http_to_linker_async(&mut linker)?;
    bindings::papote::plugin::host::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)?;
    bindings::papote::plugin::timers::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)?;
    bindings::papote::plugin::process::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)?;
    bindings::papote::plugin::secrets::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)?;
    bindings::papote::plugin::settings::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)?;
    bindings::papote::plugin::slots::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)?;
    bindings::papote::plugin::claude::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)?;
    bindings::papote::plugin::provider::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)?;
    bindings::papote::plugin::anthropic::add_to_linker::<State, HasSelf<State>>(
        &mut linker,
        |s| s,
    )?;
    bindings::papote::plugin::browser::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)?;
    bindings::papote::plugin::terminal::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)?;
    bindings::papote::plugin::run::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)?;
    bindings::papote::plugin::trash::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)?;
    bindings::papote::plugin::conversation::add_to_linker::<State, HasSelf<State>>(
        &mut linker,
        |s| s,
    )?;
    bindings::papote::plugin::confirm::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)?;
    bindings::papote::plugin::automation::add_to_linker::<State, HasSelf<State>>(
        &mut linker,
        |s| s,
    )?;
    bindings::papote::plugin::accounts::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)?;
    PluginPre::new(linker.instantiate_pre(component)?)
}

#[cfg(test)]
mod tests {
    // A broken test setup panics: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::time::SystemTime;

    #[test]
    fn a_new_entry_removes_the_stale_ones_and_old_leftovers() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, "x").unwrap();
            path
        };
        let current = file("aaaa-0001.cwasm");
        let older_component = file("bbbb-0001.cwasm");
        let older_runner = file("aaaa-0002.cwasm");
        let fresh_temp = file("cccc-0001.tmp42");
        let old_temp = file("dddd-0001.tmp7");
        let old = SystemTime::now() - Duration::from_secs(600);
        std::fs::File::options()
            .write(true)
            .open(&old_temp)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let other = file("notes.txt");

        let failed = prune(&current, Duration::from_secs(300));
        assert!(failed.is_empty(), "{failed:?}");

        assert!(current.is_file(), "the entry just written is kept");
        assert!(!older_component.exists());
        assert!(!older_runner.exists());
        assert!(fresh_temp.is_file(), "another runner may be writing it");
        assert!(!old_temp.exists());
        assert!(other.is_file(), "only cache files are removed");
    }

    /// On Windows a cache file another runner of the plugin still has loaded cannot be removed:
    /// that is expected, left for the next write, and not logged as a failure.
    #[cfg(windows)]
    #[test]
    fn a_cache_file_in_use_is_left_quietly() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let current = dir.path().join("aaaa-0001.cwasm");
        let in_use = dir.path().join("bbbb-0001.cwasm");
        std::fs::write(&current, "x").unwrap();
        std::fs::write(&in_use, "x").unwrap();
        // Shared with no one, as a mapped file is for deletion.
        let held = std::fs::File::options()
            .read(true)
            .share_mode(0)
            .open(&in_use)
            .unwrap();

        let failed = prune(&current, Duration::from_secs(300));

        assert!(failed.is_empty(), "{failed:?}");
        assert!(in_use.is_file());
        drop(held);
    }
}
