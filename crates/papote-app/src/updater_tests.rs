//! Hostile tests of [`Updates`] on Tauri's mock runtime: no window, no network. The mock app
//! has no updater plugin, so any path that reaches the network (`fetch`) panics on the missing
//! plugin state instead of silently going out; the check turns that panic into an `error`
//! state, which the tests of refused moves would see: a refused move must never get there.
//!
//! States the network would produce (an offered update, a running download) are put in place
//! through the private fields, as this module may.

use super::*;
use crate::boot_status::{BootFailure, Tracker};
use crate::policy::RestartPolicy;
use crate::supervisor::{Running, Starter, supervise};
use crate::token::LaunchToken;
use crate::update_state::fixtures::{Stage, machine_in};
use crate::update_state::{NOTHING_TO_INSTALL, UpdateState};
use async_trait::async_trait;
use std::sync::atomic::{AtomicU32, Ordering};
use tauri::test::{MockRuntime, mock_app as app};
use tokio::sync::oneshot;

/// A sidecar that never starts; the supervision loop is never even run.
struct Never;

#[async_trait]
impl Starter for Never {
    async fn start(
        &self,
        _token: &LaunchToken,
        _tracker: &Tracker,
    ) -> Result<(u16, Box<dyn Running>), BootFailure> {
        std::future::pending().await
    }
}

fn sidecar() -> Handle {
    let tracker = Arc::new(Tracker::new(Box::new(|_| {}), Box::new(|_| {}), || 0, None));
    let (handle, _task) = supervise(Arc::new(Never), RestartPolicy::default(), tracker, |_| {});
    handle
}

/// A fresh data folder in the temp folder (removed by [`Dir`]'s drop).
struct Dir(PathBuf);

impl Dir {
    fn new(what: &str) -> Dir {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("papote-updater-{what}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const BASE: &str = "https://releases.invalid/repo";

/// Sets the `updates` experimental flag in `dir`, as the server saves it.
fn set_updates_flag(dir: &Path, updates: bool) {
    let flags = papote_core::experimental::ExperimentalFlags {
        updates,
        ..Default::default()
    };
    let path = dir.join(papote_core::experimental::FILE_NAME);
    std::fs::write(path, papote_core::experimental::to_text(flags)).unwrap();
}

/// Turns the `updates` experimental flag on in `dir`, as the server saves it.
fn updates_flag_on(dir: &Path) {
    set_updates_flag(dir, true);
}

/// Saves the person's choice of `updates` off in `dir` (no file now means on).
fn updates_flag_off(dir: &Path) {
    set_updates_flag(dir, false);
}

/// Updates over `dir` with the `updates` flag on.
/// `base` is the one release repository, or why there is none.
fn updates(dir: &Dir, base: Result<String, String>) -> Updates {
    updates_flag_on(&dir.0);
    let repositories = base.map(|b| vec![b].into());
    let (u, warning) = Updates::new("0.1.0".into(), &dir.0, repositories, sidecar(), "main");
    assert_eq!(warning, None);
    u
}

/// Updates of a build that can update, from the release repository at [`BASE`].
fn configured(dir: &Dir) -> Updates {
    updates(dir, Ok(BASE.into()))
}

/// A status without its `seq`, which every status bumps: for comparing what it says.
fn bare(s: UpdateStatus) -> UpdateStatus {
    UpdateStatus { seq: 0, ..s }
}

/// Puts the machine in `stage`, as the network would have (without an update or installer).
fn put(u: &Updates, stage: Stage) {
    u.lock().machine = machine_in(stage);
}

/// A download task that runs until aborted, and a receiver that errs once it is dropped.
fn pending_download() -> (JoinHandle<()>, oneshot::Receiver<()>) {
    let (alive, dropped) = oneshot::channel::<()>();
    let task = tauri::async_runtime::spawn(async move {
        let _alive = alive;
        std::future::pending::<()>().await
    });
    (task, dropped)
}

async fn aborted(dropped: oneshot::Receiver<()>) -> bool {
    matches!(
        tokio::time::timeout(Duration::from_secs(5), dropped).await,
        Ok(Err(_))
    )
}

#[test]
fn a_corrupt_settings_file_warns_and_falls_back_to_stable() {
    let dir = Dir::new("corrupt");
    for text in [
        "{\"channel\":\"nightly\"}",
        "{\"channel\":\"BETA\"}",
        "{\"channel\":null}",
        "\0\0\0",
        "{\"channel\":\"beta\"",
    ] {
        std::fs::write(update_settings::path_in(&dir.0), text).unwrap();
        let (u, warning) = Updates::new(
            "0.1.0".into(),
            &dir.0,
            Ok(vec![BASE.into()].into()),
            sidecar(),
            "main",
        );
        assert!(warning.is_some(), "{text:?} read without a warning");
        assert_eq!(u.settings(), UpdateSettings::default(), "{text:?}");
        assert_eq!(u.status().channel, UpdateChannel::Stable);
    }
}

#[test]
fn a_build_without_key_or_repository_says_so_and_stays_so() {
    let dir = Dir::new("notconf");
    let u = updates(&dir, Err(update_source::NO_KEY.into()));
    assert_eq!(
        u.status().state,
        UpdateState::NotConfigured {
            message: update_source::NO_KEY.into()
        }
    );
    assert_eq!(u.status().version, "0.1.0");
}

#[tokio::test]
async fn checking_a_build_that_cannot_update_never_reaches_the_network() {
    let dir = Dir::new("notconf-check");
    let u = updates(&dir, Err(update_source::NO_REPOSITORY.into()));
    let status = u.check(app().handle()).await;
    assert!(matches!(status.state, UpdateState::NotConfigured { .. }));
    assert_eq!(status.last_checked, None);
}

#[tokio::test]
async fn a_second_check_while_checking_downloading_or_ready_never_reaches_the_network() {
    for stage in [Stage::Checking, Stage::Downloading, Stage::Ready] {
        let dir = Dir::new("skip");
        let u = configured(&dir);
        put(&u, stage);
        let before = bare(u.status());
        // Would panic on the mock app's missing updater plugin if it went to fetch.
        let after = u.check(app().handle()).await;
        assert_eq!(
            bare(after),
            before,
            "a check from {stage:?} changed the status"
        );
    }
}

#[test]
fn downloading_with_nothing_found_is_refused_in_every_state() {
    for stage in [
        Stage::Idle,
        Stage::Checking,
        Stage::Error,
        Stage::Ready,
        Stage::Downloading,
    ] {
        let dir = Dir::new("dl");
        let u = configured(&dir);
        put(&u, stage);
        let before = bare(u.status());
        assert!(
            u.download(app().handle()).is_err(),
            "download from {stage:?}"
        );
        assert_eq!(
            bare(u.status()),
            before,
            "a refused download from {stage:?}"
        );
        assert!(
            u.lock().download.is_none(),
            "a task was started from {stage:?}"
        );
    }
}

#[tokio::test]
async fn installing_before_the_download_completes_is_refused() {
    for stage in [
        Stage::Idle,
        Stage::Checking,
        Stage::Available,
        Stage::Downloading,
        Stage::Error,
    ] {
        let dir = Dir::new("inst");
        let u = configured(&dir);
        put(&u, stage);
        let before = bare(u.status());
        assert!(
            u.install(app().handle()).await.is_err(),
            "install from {stage:?}"
        );
        assert_eq!(bare(u.status()), before, "a refused install from {stage:?}");
    }
}

#[tokio::test]
async fn ready_without_verified_bytes_is_refused_and_does_not_lock_install_out() {
    let dir = Dir::new("nobytes");
    let u = configured(&dir);
    put(&u, Stage::Ready);
    let err = u.install(app().handle()).await.unwrap_err();
    assert_eq!(err, NOTHING_TO_INSTALL);
    assert!(
        u.lock().machine.can_install().is_ok(),
        "a refused install left the install guard set"
    );
}

#[test]
fn the_exit_hook_installs_nothing_unless_on_quit_and_ready() {
    for install in [UpdateInstall::Ask, UpdateInstall::OnQuit] {
        for stage in [
            Stage::Idle,
            Stage::Available,
            Stage::Downloading,
            Stage::Ready,
            Stage::Error,
        ] {
            let dir = Dir::new("quit");
            let u = configured(&dir);
            u.lock().settings.install = install;
            put(&u, stage);
            let before = bare(u.status());
            u.install_on_quit();
            assert_eq!(bare(u.status()), before, "{install:?} from {stage:?}");
        }
    }
}

#[tokio::test]
async fn the_commands_refuse_while_updates_are_off_and_answer_once_on() {
    let dir = Dir::new("flag");
    updates_flag_off(&dir.0);
    let (u, _) = Updates::new(
        "0.1.0".into(),
        &dir.0,
        Ok(vec![BASE.into()].into()),
        sidecar(),
        "main",
    );
    let refused = u.require_enabled().await.unwrap_err();
    assert!(refused.contains("Settings › Experimental"), "{refused}");
    // Saved by the server while the app runs: seen by the next command.
    updates_flag_on(&dir.0);
    assert_eq!(u.require_enabled().await, Ok(()));
}

#[test]
fn the_exit_hook_does_not_install_beside_a_running_install() {
    let dir = Dir::new("quit-twice");
    let u = configured(&dir);
    u.lock().settings.install = UpdateInstall::OnQuit;
    put(&u, Stage::Ready);
    u.lock().machine.start_install().unwrap();
    u.install_on_quit();
    assert!(u.lock().machine.can_install().is_err());
}

#[test]
fn cancel_without_a_download_changes_nothing() {
    for stage in [
        Stage::Idle,
        Stage::Checking,
        Stage::Available,
        Stage::Ready,
        Stage::Error,
    ] {
        let dir = Dir::new("cancel");
        let u = configured(&dir);
        put(&u, stage);
        let before = bare(u.status());
        let generation = u.lock().generation;
        assert_eq!(
            bare(u.cancel(app().handle())),
            before,
            "cancel from {stage:?}"
        );
        assert_eq!(u.lock().generation, generation);
    }
}

#[tokio::test]
async fn cancel_mid_download_aborts_the_task_and_outdates_its_late_news() {
    let dir = Dir::new("cancel-mid");
    let u = configured(&dir);
    put(&u, Stage::Downloading);
    let (task, dropped) = pending_download();
    let generation = {
        let mut inner = u.lock();
        inner.download = Some(task);
        inner.generation
    };
    u.cancel(app().handle());
    assert!(aborted(dropped).await, "the download task kept running");
    let inner = u.lock();
    assert!(inner.download.is_none());
    assert!(
        inner.generation > generation,
        "a task that finished before the abort would still mark its download ready"
    );
}

#[test]
fn a_panic_holding_the_lock_does_not_kill_the_updater() {
    let dir = Dir::new("poison");
    let u = configured(&dir);
    let v = u.clone();
    let _ = std::thread::spawn(move || {
        let _held = v.0.inner.lock();
        panic!("a panic while holding the update lock");
    })
    .join();
    assert!(u.0.inner.is_poisoned());
    assert_eq!(u.status().state, UpdateState::Idle);
    put(&u, Stage::Available);
    assert!(matches!(u.status().state, UpdateState::Available { .. }));
}

#[test]
fn status_after_an_error_keeps_the_last_success() {
    let dir = Dir::new("err");
    let u = configured(&dir);
    {
        let mut inner = u.lock();
        inner.machine.start_check();
        inner.machine.checked(None, 7);
        inner.machine.start_check();
        inner.machine.failed("offline".into());
    }
    let s = u.status();
    assert_eq!(s.last_checked, Some(7));
    assert!(matches!(s.state, UpdateState::Error { .. }));
}

#[test]
fn now_is_after_the_epoch() {
    assert!(now_ms() > 1_600_000_000_000);
}

#[path = "updater_check_tests.rs"]
mod check;

#[path = "updater_download_tests.rs"]
mod download;

#[path = "updater_commands_tests.rs"]
mod commands;

#[path = "updater_settings_tests.rs"]
mod settings;

/// A sidecar that starts at once on port 4100 and runs until stopped.
struct Runs;

struct Running4100;

#[async_trait]
impl Running for Running4100 {
    async fn exited(&mut self) -> String {
        std::future::pending().await
    }
    async fn stop(self: Box<Self>, _grace: Duration) {}
}

#[async_trait]
impl Starter for Runs {
    async fn start(
        &self,
        _token: &LaunchToken,
        _tracker: &Tracker,
    ) -> Result<(u16, Box<dyn Running>), BootFailure> {
        Ok((4100, Box::new(Running4100)))
    }
}

#[tokio::test]
async fn a_failed_install_after_the_sidecar_stopped_starts_it_again() {
    let tracker = Arc::new(Tracker::new(Box::new(|_| {}), Box::new(|_| {}), || 0, None));
    let (sidecar, task) = supervise(Arc::new(Runs), RestartPolicy::default(), tracker, |_| {});
    tokio::spawn(task);
    let wait = Duration::from_secs(5);
    assert!(sidecar.launch(wait).await.is_ok());

    let dir = Dir::new("install-failed");
    updates_flag_on(&dir.0);
    let repositories = Ok(vec![BASE.to_owned()].into());
    let (u, _) = Updates::new(
        "0.1.0".into(),
        &dir.0,
        repositories,
        sidecar.clone(),
        "main",
    );
    put(&u, Stage::Ready);
    u.lock().machine.start_install().unwrap();
    // What the updater's `on_before_exit` does just before it tries the installer.
    sidecar.shutdown(wait).await;
    assert_eq!(
        sidecar.launch(wait).await.unwrap_err(),
        "Papote is closing."
    );

    let status = u.install_failed(app().handle(), "the installer could not be started");
    let UpdateState::Error { message, .. } = status.state else {
        panic!("{:?}", status.state);
    };
    assert_eq!(
        message,
        "Installing Papote's update failed: the installer could not be started."
    );
    assert_eq!(sidecar.launch(wait).await.map(|l| l.port), Ok(4100));
}
