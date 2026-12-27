//! Compiling wasm plugins' components ahead of their start (decided by the person: compile at
//! add time). Compiling a component takes seconds (more for a large JavaScript one in a debug
//! build); loading its compiled code takes milliseconds. A first start that compiled under the
//! start timeout could be killed before it wrote the cache, and fail again at every start.
//!
//! So the host compiles when a wasm plugin is added to a workspace and, for those already
//! added, when the server loads them ([`Host::precompile`], from `set_added`), by running the
//! runner in its compile-only mode (`papote-plugin-runner --compile <component> <cache>`):
//! wasmtime stays in the runner, out of the host and the core. One compile per plugin serves
//! all its workspaces: the component and the cache (`<app data>/compiled/<plugin id>/`) are
//! the plugin's, not a workspace's. A start waits for the compile under way, or starts one,
//! before it spawns the runner; the start timeout counts from the spawn, after the compile.
//!
//! A compile is keyed by the plugin and the component file's path, size and modification time:
//! a done compile serves every start until the file, or the manifest's `component`, changes. A
//! failed one is the error of the start that waited for it; the next start compiles again. Its
//! result is the SHA-256 the runner printed of the bytes it compiled, so the digest logged is
//! that of the code that runs, not of the file as it was before the compile.
//!
//! A start waits for the compile before it takes the slot's start lock ([`Inner::compile_of`]),
//! so a restart during a compile is not held up by it.

use crate::host::{Host, Inner, lock};
use crate::lifecycle::spoken;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::manifest::{BackendKind, Manifest, is_bare_program};
use papote_process::{Limits, Spec};
// The start (`start.rs`) takes the component's digest from here.
pub(crate) use crate::files::sha256_file;
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tokio::sync::watch;

/// The longest a compile may take before it is stopped and counted as failed.
const COMPILE_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// What the runner's compile-only mode may print that is kept, for the error.
const COMPILE_OUTPUT: usize = 64 * 1024;

/// A compile's result: the SHA-256 (lowercase hex) of the component compiled, or why it failed,
/// worded for the person.
pub(crate) type Outcome = Result<String, String>;

/// The component file as it is on disk: a compile done for one stamp serves until it changes.
/// The path is part of it: another file of the same size and time is another component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stamp {
    path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
    /// The stamp of `path`. Blocking.
    pub(crate) fn of(path: &Path) -> std::io::Result<Stamp> {
        let meta = std::fs::metadata(path)?;
        Ok(Stamp {
            path: path.to_owned(),
            len: meta.len(),
            modified: meta.modified().ok(),
        })
    }
}

struct Job {
    stamp: Stamp,
    done: watch::Receiver<Option<Outcome>>,
}

/// The compiles under way or done, one per plugin.
#[derive(Default)]
pub(crate) struct Compiles {
    jobs: Mutex<HashMap<String, Job>>,
}

impl Compiles {
    /// The compile of `key` for its component as `stamp` says it is: the one under way or done
    /// for that stamp, else a new one, `job`, spawned now. A failed compile is not reused.
    pub(crate) fn get_or_start<F, Fut>(
        &self,
        key: &str,
        stamp: Stamp,
        job: F,
    ) -> watch::Receiver<Option<Outcome>>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Outcome> + Send + 'static,
    {
        let mut jobs = lock(&self.jobs);
        if let Some(j) = jobs.get(key) {
            let failed = matches!(&*j.done.borrow(), Some(Err(_)));
            if j.stamp == stamp && !failed {
                return j.done.clone();
            }
        }
        let (tx, rx) = watch::channel(None);
        let compile = job();
        tokio::spawn(async move {
            let outcome = compile.await;
            let _ = tx.send(Some(outcome));
        });
        jobs.insert(
            key.to_owned(),
            Job {
                stamp,
                done: rx.clone(),
            },
        );
        rx
    }
}

/// Waits for the compile `rx` follows to end.
pub(crate) async fn finished(mut rx: watch::Receiver<Option<Outcome>>) -> Outcome {
    match rx.wait_for(Option::is_some).await {
        Ok(done) => done
            .clone()
            .unwrap_or_else(|| Err("its component's compile gave no result".into())),
        Err(_) => Err("its component's compile ended without a result".into()),
    }
}

/// The component of a wasm manifest, as a path in `dir`.
pub(crate) fn component_of(dir: &Path, m: &Manifest) -> Option<PathBuf> {
    let backend = m.backend.as_ref()?;
    if backend.kind() != BackendKind::Wasm {
        return None;
    }
    Some(dir.join(backend.component.as_deref()?))
}

/// The file of a plugin's backend a grant pins by hash, as a path in `dir`: a wasm manifest's
/// component, or the program of a native manifest's `run` for this OS when it is a file of the
/// plugin's folder. `None` for a native program found on the `PATH` by its bare name (nothing
/// of the plugin's to pin) or a manifest without a backend.
pub(crate) fn backend_file(dir: &Path, m: &Manifest) -> Option<PathBuf> {
    if let Some(component) = component_of(dir, m) {
        return Some(component);
    }
    let backend = m.backend.as_ref()?;
    if backend.kind() != BackendKind::Native {
        return None;
    }
    let program = backend.argv(std::env::consts::OS).first()?;
    (!is_bare_program(program)).then(|| dir.join(program))
}

/// The SHA-256 the runner's compile-only mode printed (its last line on stdout): that of the
/// bytes it compiled. `None` unless that line is 64 lowercase hex digits.
pub(crate) fn printed_digest(stdout: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(stdout);
    let line = text.lines().rev().map(str::trim).find(|l| !l.is_empty())?;
    let hex = line.len() == 64 && line.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    hex.then(|| line.to_owned())
}

/// Runs `runner --compile <component> <cache>`; the outcome is the digest it printed.
async fn compile(runner: PathBuf, component: PathBuf, cache: PathBuf) -> Outcome {
    compile_within(runner, component, cache, COMPILE_TIMEOUT).await
}

/// [`compile`], stopped after `timeout` (a test's is short).
async fn compile_within(
    runner: PathBuf,
    component: PathBuf,
    cache: PathBuf,
    timeout: Duration,
) -> Outcome {
    // The compile runs no guest code, but it is a process started for an untrusted plugin:
    // it gets the allow-list a start gives, never the server's whole environment.
    let spec = crate::native_env::allow_listed(Spec::new(&runner))
        .arg("--compile")
        .arg(&component)
        .arg(&cache);
    let limits = Limits {
        timeout,
        max_output: COMPILE_OUTPUT,
    };
    let done = papote_process::run(&spec, limits)
        .await
        .map_err(|e| format!("could not compile its component: {e}"))?;
    match done.status {
        Some(status) if status.success() => printed_digest(&done.stdout)
            .ok_or_else(|| "the plugin runner did not say which component it compiled".into()),
        Some(status) => {
            let stderr = String::from_utf8_lossy(&done.stderr);
            let tail: Vec<&str> = stderr.lines().rev().take(5).collect();
            let tail: Vec<&str> = tail.into_iter().rev().collect();
            Err(format!(
                "could not compile its component ({status}): {}",
                tail.join("\n")
            ))
        }
        None => Err(format!(
            "compiling its component took over {}, so it was stopped",
            spoken(timeout)
        )),
    }
}

impl Inner {
    /// The compile of plugin `id`'s `component`: the one under way or done for the file as it
    /// is now, else a new one; waits for it to end. Needs the sandbox.
    pub(crate) async fn compiled(self: &Arc<Self>, id: &str, component: PathBuf) -> Outcome {
        finished(self.compile_job(id, component).await?).await
    }

    /// As [`Inner::compiled`], without waiting: the compile to follow.
    pub(crate) async fn compile_job(
        self: &Arc<Self>,
        id: &str,
        component: PathBuf,
    ) -> Result<watch::Receiver<Option<Outcome>>, String> {
        let sandbox = self
            .sandbox
            .as_ref()
            .ok_or("it is a wasm plugin and this Papote was started without the plugin runner")?;
        let file = component.clone();
        let stamp = tokio::task::spawn_blocking(move || Stamp::of(&file))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("cannot read its component {}: {e}", component.display()))?;
        let (runner, cache) = (sandbox.runner.clone(), sandbox.compiled_root().join(id));
        let (tray, begin) = (self.background(), self.compiling(id));
        Ok(self.compiles.get_or_start(id, stamp, move || {
            // Only a compile that starts is shown, for as long as it runs.
            let shown = tray.scope(begin);
            async move {
                let _shown = shown;
                compile(runner, component, cache).await
            }
        }))
    }
}

impl Host {
    /// Compiles, in the background, the components of the wasm plugins of `list` (a
    /// workspace's grants) that may start as wasm, unless a compile of each is done or under
    /// way. Nothing without a runner on disk, or outside a tokio runtime (the server always
    /// calls it within one).
    pub(crate) fn precompile(&self, list: &[PluginGrant]) {
        let Some(sandbox) = &self.inner.sandbox else {
            return;
        };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        for grant in list {
            let Some(entry) = self.inner.entry(grant.plugin.as_str()) else {
                continue;
            };
            let Ok(m) = &entry.manifest else { continue };
            let Some(component) = component_of(&entry.dir, m) else {
                continue;
            };
            if grant.allows(BackendKind::Wasm).is_err() {
                continue;
            }
            let (inner, id, runner) = (
                self.inner.clone(),
                grant.plugin.to_string(),
                sandbox.runner.clone(),
            );
            runtime.spawn(async move {
                // A missing runner is said by the start; a failure, by the start that waits.
                let there = tokio::task::spawn_blocking(move || runner.is_file()).await;
                if there.unwrap_or(false) {
                    let _ = inner.compiled(&id, component).await;
                }
            });
        }
    }
}

#[cfg(test)]
#[path = "compile_tests.rs"]
mod tests;
