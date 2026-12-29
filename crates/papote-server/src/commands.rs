//! The core's command ports over real processes (wiki: Core tools and cards ›
//! `papote.run_trimmed`; Token savings › The core bundles the `rtk` binary).
//!
//! - [`ProcessCommands`] runs a program the core checked through `papote-process`: from where
//!   the core found it on `PATH` for this call, arguments verbatim, from an **empty
//!   environment** built by the core's `clean_environment` (`PATH` of the folders of this
//!   program and of those the conversation already ran, a temporary folder made for the run
//!   under the app data and removed after, `SystemRoot` on Windows), the person's **real home
//!   folders** (`HOME`, `USERPROFILE`, `APPDATA`, `LOCALAPPDATA` from the server's own
//!   environment, when set: [`host_homes`]), on Windows `PATHEXT` and `ComSpec` so a command
//!   can start a `.cmd` shim or `cmd.exe` ([`host_windows_shell`]; `PATH` itself is never
//!   widened), and the **core proxy's variables** with a
//!   credential of its own, owner `papote`, whose hosts the conversation's approval level
//!   judges ([`LevelHosts`]), withdrawn when the run ends. The hosts the proxy refused that
//!   credential come back with the result. Dropping a run (Stop) kills its tree.
//! - [`RtkCompactor`] pipes output through the bundled `rtk` (`rtk pipe -f <filter>`), run
//!   from **beside the server's executable**, never from `PATH`, the way the plugin runner is
//!   found, once its pinned version checked out (`crate::rtk`). A missing or wrong `rtk` is
//!   [`CompactError::Unavailable`]; the core then shows the output raw and says so.

use async_trait::async_trait;
use papote_core::command::reach::NetworkJudge;
use papote_core::command::runner::{
    CommandError, CommandFinished, CommandRequest, CommandRunner, host_homes, host_windows_shell,
};
use papote_core::plugin::activity::Activity;
use papote_core::plugin::activity_log::ActivityLog;
use papote_core::plugin::names::GrantOwner;
use papote_core::plugin::permissions::HostOs;
use papote_core::plugin::program_env::{ProgramEnv, clean_environment};
use papote_core::plugin::sandbox::ProxyAccess;
use papote_process::{Limits, ProcessError, Spec, run_folders};
use papote_proxy::{HostJudge, ProxyHandle};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::io::AsyncReadExt;

pub use crate::rtk::{RtkCompactor, rtk_file_name};

/// The folder under the app data where each command gets its temporary folder.
pub const COMMAND_RUNS: &str = ".papote-runs/papote";

/// Where Activity goes: the workspace's log, under `papote`.
pub type ActivityReport = Arc<dyn Fn(Activity) + Send + Sync>;

/// A report into `log`.
pub fn into_log(log: Arc<ActivityLog>) -> ActivityReport {
    Arc::new(move |a| {
        log.record(a);
    })
}

/// Runs the core's commands as the person, through `papote-process`.
pub struct ProcessCommands {
    runs: PathBuf,
    proxy: Option<ProxyHandle>,
    report: ActivityReport,
    next: AtomicU64,
}

impl ProcessCommands {
    /// Runs under `app_data` (made absolute by the caller), through `proxy` when there is one,
    /// reporting to `report`.
    ///
    /// Inside a tokio runtime it also sweeps, in the background, the run folders a crashed server
    /// left there ([`sweep_stale`]).
    pub fn new(app_data: &Path, proxy: Option<ProxyHandle>, report: ActivityReport) -> Self {
        let runs = app_data.join(COMMAND_RUNS);
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let _sweep = rt.spawn_blocking({
                let runs = runs.clone();
                move || sweep_stale(&runs)
            });
        }
        Self {
            runs,
            proxy,
            report,
            next: AtomicU64::new(0),
        }
    }

    /// A fresh folder name for one run.
    fn run_folder(&self) -> PathBuf {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        self.runs.join(run_folders::run_folder_name(n))
    }
}

/// Removes the run folders under `runs` whose owner process is gone: a server that crashed
/// mid-command. Those of this server and of another one still running (two windows on one
/// app data) stay. A folder that cannot be removed (a file still locked) is logged and left.
/// Blocking.
pub fn sweep_stale(runs: &Path) {
    let swept = run_folders::sweep(runs);
    for (path, e) in &swept.failed {
        eprintln!(
            "papote-server: cannot remove the leftover command folder {}: {e}",
            path.display()
        );
    }
}

/// What a run holds until it ends, however it ends (a drop on Stop included): its proxy
/// credential, withdrawn, and its folder, removed off the async threads.
struct RunGuard {
    folder: PathBuf,
    proxy: Option<(ProxyHandle, String)>,
}

impl Drop for RunGuard {
    fn drop(&mut self) {
        if let Some((proxy, credential)) = &self.proxy {
            proxy.credentials().withdraw(credential);
        }
        let folder = self.folder.clone();
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            rt.spawn_blocking(move || {
                // Gone already, or held by a process the OS has not reaped yet: left behind.
                let _ = std::fs::remove_dir_all(folder);
            });
        }
    }
}

/// The core's judge of a run's hosts as the proxy asks it: the conversation's approval level,
/// its workspace's Always deny list and what **Allow once** lent the turn
/// ([`NetworkJudge::allows`]). Papote keeps no host list of its own.
#[derive(Debug)]
pub struct LevelHosts(pub Arc<NetworkJudge>);

impl HostJudge for LevelHosts {
    fn allows(&self, entry: &str) -> bool {
        self.0.allows(entry)
    }
}

fn failed(e: impl std::fmt::Display) -> CommandError {
    CommandError::Failed(e.to_string())
}

#[async_trait]
impl CommandRunner for ProcessCommands {
    async fn run(&self, request: CommandRequest) -> Result<CommandFinished, CommandError> {
        if !tokio::fs::metadata(&request.path)
            .await
            .is_ok_and(|m| m.is_file())
        {
            return Err(CommandError::ProgramMissing {
                name: request.program.clone(),
                path: request.path.display().to_string(),
            });
        }
        if !tokio::fs::metadata(&request.cwd)
            .await
            .is_ok_and(|m| m.is_dir())
        {
            return Err(CommandError::BadCwd(format!(
                "{} is not a folder",
                request.cwd.display()
            )));
        }
        let folder = self.run_folder();
        let temp = folder.join("temp");
        let mut guard = RunGuard {
            folder,
            proxy: None,
        };
        tokio::fs::create_dir_all(&temp).await.map_err(failed)?;
        let mut access = None;
        let mut refused = None;
        if let Some(proxy) = &self.proxy {
            let judge = Arc::new(LevelHosts(request.hosts.clone()));
            let (credential, watch) = proxy
                .credentials()
                .issue_for_run(&request.workspace, GrantOwner::core(), judge)
                .map_err(failed)?;
            access = Some(ProxyAccess {
                address: proxy.address().to_string(),
                credential: credential.clone(),
            });
            guard.proxy = Some((proxy.clone(), credential));
            refused = Some(watch);
        }
        let os = HostOs::current();
        let host = |name: &str| std::env::var(name).ok();
        let mut extra = host_homes(host);
        extra.extend(host_windows_shell(os, host));
        let env = clean_environment(&ProgramEnv {
            os,
            program_dirs: request.program_dirs.clone(),
            home: None,
            temp,
            proxy: access,
            system_root: std::env::var_os("SystemRoot").map(PathBuf::from),
            extra,
        });
        let mut spec = Spec::new(&request.path)
            .args(&request.args)
            .cwd(&request.cwd)
            .env_clear();
        for (name, value) in env {
            spec = spec.env(name, value);
        }
        let limits = Limits {
            timeout: request.timeout,
            max_output: request.max_output,
        };
        let finished = papote_process::run(&spec, limits)
            .await
            .map_err(|e| match e {
                ProcessError::Spawn { source, .. }
                    if source.kind() == std::io::ErrorKind::NotFound =>
                {
                    CommandError::ProgramMissing {
                        name: request.program.clone(),
                        path: request.path.display().to_string(),
                    }
                }
                other => failed(other),
            })?;
        drop(guard);
        Ok(CommandFinished {
            exit_code: finished.status.and_then(|s| s.code()),
            timed_out: finished.timed_out(),
            stdout: String::from_utf8_lossy(&finished.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&finished.stderr).into_owned(),
            dropped: finished.dropped,
            refused_hosts: refused.map(|w| w.take()).unwrap_or_default(),
        })
    }

    async fn read_file(
        &self,
        path: PathBuf,
        root: PathBuf,
        max_bytes: usize,
    ) -> Result<String, String> {
        read_inside(&path, &root, max_bytes).await
    }

    fn report(&self, activity: Activity) {
        (self.report)(activity);
    }
}

/// `papote.trim_log`'s read of `path`, which the core found lexically inside `root`: refused
/// when `path` is itself a link, or when its canonical form (every link and junction on the way
/// resolved) leaves `root`'s, so a link in a cloned repository cannot bring a file from
/// elsewhere (`~/.aws/credentials`) into the model's context (wiki: Threat model, Path
/// traversal). Only a regular file is opened, checked again once opened: a FIFO an earlier
/// command left in the workspace would hold a blocking thread on `open` that Stop cannot take
/// back. At most `max_bytes` are read. A hard link is not seen (Threat model, accepted risks).
async fn read_inside(path: &Path, root: &Path, max_bytes: usize) -> Result<String, String> {
    let cannot = |e: std::io::Error| format!("{} cannot be read: {e}", path.display());
    let refused = || {
        format!(
            "{} is outside the working folder: a link leading out of it is not followed",
            path.display()
        )
    };
    let not_a_file = || format!("{} is not a regular file", path.display());
    let meta = tokio::fs::symlink_metadata(path).await.map_err(cannot)?;
    if meta.file_type().is_symlink() {
        return Err(refused());
    }
    if !meta.is_file() {
        return Err(not_a_file());
    }
    let real_root = tokio::fs::canonicalize(root)
        .await
        .map_err(|e| format!("the working folder cannot be read: {e}"))?;
    let real = tokio::fs::canonicalize(path).await.map_err(cannot)?;
    if !real.starts_with(&real_root) {
        return Err(refused());
    }
    let file = tokio::fs::File::open(&real).await.map_err(cannot)?;
    if !file.metadata().await.is_ok_and(|m| m.is_file()) {
        return Err(not_a_file());
    }
    let mut bytes = Vec::new();
    file.take(max_bytes as u64)
        .read_to_end(&mut bytes)
        .await
        .map_err(cannot)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Makes `link` lead to `target`; `false` where the system refuses (Windows without the
    /// right to make links), so the test checks what it can.
    fn link_to(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, link);
        #[cfg(windows)]
        let made = if target.is_dir() {
            std::os::windows::fs::symlink_dir(target, link)
        } else {
            std::os::windows::fs::symlink_file(target, link)
        };
        made.is_ok()
    }

    #[tokio::test]
    async fn trim_log_reads_only_inside_the_workspace_folder() {
        let ws = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        std::fs::write(ws.path().join("ci.log"), "error: x\nok").unwrap();
        let private = elsewhere.path().join("credentials");
        std::fs::write(&private, "not for the model").unwrap();

        let log = read_inside(&ws.path().join("ci.log"), ws.path(), 5).await;
        assert_eq!(log.as_deref(), Ok("error"));
        let out = read_inside(&private, ws.path(), 100).await.unwrap_err();
        assert!(out.contains("outside the working folder"), "{out}");

        let link = ws.path().join("linked.log");
        if link_to(&private, &link) {
            let refused = read_inside(&link, ws.path(), 100).await.unwrap_err();
            assert!(refused.contains("outside the working folder"), "{refused}");
        }
        let folder = ws.path().join("logs");
        if link_to(elsewhere.path(), &folder) {
            let through = read_inside(&folder.join("credentials"), ws.path(), 100).await;
            let refused = through.unwrap_err();
            assert!(refused.contains("outside the working folder"), "{refused}");
        }
    }

    #[tokio::test]
    async fn trim_log_opens_only_a_regular_file() {
        let ws = tempfile::tempdir().unwrap();
        let folder = ws.path().join("logs");
        std::fs::create_dir(&folder).unwrap();
        let refused = read_inside(&folder, ws.path(), 100).await.unwrap_err();
        assert!(refused.ends_with("is not a regular file"), "{refused}");
    }

    #[test]
    fn the_proxy_asks_the_level_and_always_deny_wins_over_a_wildcard_row() {
        use papote_core::permission_items::{
            ApprovalLevel, Item, Preset, RiskSizes, Rule, SizeCondition, State,
        };
        let mut level = ApprovalLevel::preset(Preset::AskEvery);
        level.rules.push(Rule {
            item: Item::parse("network:https://*.example.com").unwrap(),
            size: SizeCondition::Any,
            state: State::Allow,
            once_a_turn: false,
        });
        let judge = LevelHosts(Arc::new(NetworkJudge {
            level,
            always_deny: vec![Item::parse("network:https://evil.example.com").unwrap()],
            sizes: RiskSizes::shipped(),
            lent: vec!["https://crates.io".into()],
        }));
        assert!(judge.allows("https://ok.example.com"));
        assert!(!judge.allows("https://evil.example.com"), "Always deny");
        assert!(judge.allows("https://crates.io"), "lent by Allow once");
        assert!(
            !judge.allows("https://docs.rs"),
            "the level asks: refused this run"
        );
    }
}
