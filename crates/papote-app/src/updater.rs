//! Papote updating itself, with Tauri's updater: check the channel's feed, download the signed
//! installer, install it when the person says so (or as Papote quits, under `on-quit`).
//!
//! [`Updates`] holds the settings, the [`Machine`] and what the updater returned (the update
//! offered, the downloaded installer). Every change is sent to the shell as an `update-status`
//! event carrying the whole [`UpdateStatus`], so the shell never has to merge partial news;
//! its `seq` lets the shell drop an event that arrives after a newer one.
//!
//! A check ends within [`CHECK_TIMEOUT`] ([`check_limit`]), and what the unsigned feed offers
//! is refused unless strictly newer, consistent and served from the release repository
//! ([`update_offer`]). The updater verifies the installer's minisign signature against
//! `plugins.updater.pubkey` when it downloads, and (`requireSignedVersion`) that it was signed
//! for the version offered; nothing unverified is ever kept as ready. A download is bounded in
//! size and time ([`crate::download_guard`]); downloading and installing are in
//! [`updater_install`](install).
//!
//! Installing stops the sidecar first (its database closes cleanly), then hands over to the
//! installer, which closes the app; on Windows the NSIS installer runs in passive mode and
//! starts the new Papote when done. An installer that does not start leaves Papote running: the
//! sidecar is started again ([`crate::supervisor::Handle::resume`]).
//!
//! **Behind the `updates` experimental flag** (Settings › Experimental, read from the server's
//! `experimental.json` by [`experimental_flag`]): while it is off nothing checks on a schedule,
//! nothing installs on quit, and the commands refuse.

use crate::check_limit::{self, CHECK_TIMEOUT};
use crate::download_redirect;
use crate::error_chain::{full_chain, with_cause};
use crate::experimental_flag::{self, UpdatesFlag};
use crate::log_file::now_ms;
use crate::release_mirrors;
use crate::supervisor::{Handle, STOP_WAIT};
use crate::update_offer::{self, Offer};
use crate::update_settings::{self, UpdateChannel, UpdateCheck, UpdateInstall, UpdateSettings};
use crate::update_source;
use crate::update_state::{CheckStart, Machine, Offered, UpdateStatus, check_due};
use papote_core::release_repositories::ReleaseSources;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Runtime, Url};
use tauri_plugin_updater::{Update, Updater, UpdaterExt};

/// The event the shell listens to; its payload is an [`UpdateStatus`].
pub const EVENT: &str = "update-status";

/// How long the first automatic check waits after start, so it never slows the window down.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(20);

/// How often the schedule wakes to see whether a daily check is due. Short against a day, so
/// a computer that slept through the deadline checks soon after waking.
const SCHEDULE_TICK: Duration = Duration::from_secs(60 * 60);

/// Papote's update state, shared by the commands, the schedule and the exit hook.
#[derive(Clone)]
pub struct Updates(Arc<Shared>);

struct Shared {
    /// The running version.
    version: String,
    /// `updates.json` in the data folder.
    settings_path: PathBuf,
    /// Held from writing the settings file to applying them: saves never interleave (they
    /// share the file's `.tmp`) and the last one written is the one in memory.
    saving: tokio::sync::Mutex<()>,
    /// The vetted release repositories, in the order they are tried, and the installers
    /// prefix, or why this build cannot update.
    sources: Result<ReleaseSources, String>,
    /// The sidecar, stopped before an install.
    sidecar: Handle,
    /// The window to tell.
    window: String,
    /// The `updates` experimental flag: off, nothing here runs or answers.
    flag: UpdatesFlag,
    inner: Mutex<Inner>,
}

struct Inner {
    settings: UpdateSettings,
    machine: Machine,
    /// The update offered by the last check (kept through its download).
    offered: Option<(Update, Offered)>,
    /// The verified installer's bytes, once downloaded.
    installer: Option<Arc<Vec<u8>>>,
    /// The download running, to cancel it.
    download: Option<JoinHandle<()>>,
    /// Bumped when the channel changes, so a check or download that started before is ignored.
    generation: u64,
    /// The `seq` of the last status answered or emitted.
    seq: u64,
}

impl Updates {
    /// Reads the settings and decides whether this build can update. Returns a warning to log
    /// when the settings file could not be read (the defaults are used).
    pub fn new(
        version: String,
        data_dir: &Path,
        sources: Result<ReleaseSources, String>,
        sidecar: Handle,
        window: &str,
    ) -> (Self, Option<String>) {
        let settings_path = update_settings::path_in(data_dir);
        let (settings, warning) = update_settings::load(&settings_path);
        let machine = Machine::new(sources.as_ref().map(|_| ()).map_err(Clone::clone));
        let shared = Shared {
            version,
            settings_path,
            saving: tokio::sync::Mutex::new(()),
            sources,
            sidecar,
            window: window.to_string(),
            flag: UpdatesFlag::read(data_dir),
            inner: Mutex::new(Inner {
                settings,
                machine,
                offered: None,
                installer: None,
                download: None,
                generation: 0,
                seq: 0,
            }),
        };
        (Updates(Arc::new(shared)), warning)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The status as the shell shows it, with the next `seq`.
    pub fn status(&self) -> UpdateStatus {
        let mut inner = self.lock();
        self.next_status(&mut inner)
    }

    /// The status now, with the next `seq`. Called under the lock, so the order of the `seq`s
    /// is the order of the changes, whatever order the events then arrive in.
    fn next_status(&self, inner: &mut Inner) -> UpdateStatus {
        inner.seq += 1;
        UpdateStatus {
            seq: inner.seq,
            version: self.0.version.clone(),
            channel: inner.settings.channel,
            last_checked: inner.machine.last_checked(),
            state: inner.machine.state().clone(),
        }
    }

    fn tell<R: Runtime>(&self, app: &AppHandle<R>, status: &UpdateStatus) {
        if let Err(e) = app.emit_to(self.0.window.as_str(), EVENT, status) {
            eprintln!("papote-app: could not send {EVENT}: {e}");
        }
    }

    /// Applies `change` under the lock, then tells the window the status it led to and returns
    /// that same status (`seq` included).
    fn change<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        change: impl FnOnce(&mut Inner),
    ) -> UpdateStatus {
        let status = {
            let mut inner = self.lock();
            change(&mut inner);
            self.next_status(&mut inner)
        };
        self.tell(app, &status);
        status
    }

    /// [`Self::change`] for the news of a task started at `generation`: dropped, untold, when
    /// the channel changed or the task was cancelled since.
    fn change_if_current<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        generation: u64,
        change: impl FnOnce(&mut Inner),
    ) {
        let status = {
            let mut inner = self.lock();
            if inner.generation != generation {
                return;
            }
            change(&mut inner);
            self.next_status(&mut inner)
        };
        self.tell(app, &status);
    }

    /// The current settings.
    pub fn settings(&self) -> UpdateSettings {
        self.lock().settings
    }

    /// Saves new settings. A new channel forgets what the old one offered (a running
    /// download is cancelled).
    pub async fn set_settings<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        settings: UpdateSettings,
    ) -> Result<UpdateSettings, String> {
        let _saving = self.0.saving.lock().await;
        let path = self.0.settings_path.clone();
        tauri::async_runtime::spawn_blocking(move || update_settings::save(&path, &settings))
            .await
            .map_err(|e| format!("Saving the update settings failed: {e}"))??;
        self.change(app, |inner| {
            if inner.settings.channel != settings.channel {
                if let Some(task) = inner.download.take() {
                    task.abort();
                }
                inner.offered = None;
                inner.installer = None;
                inner.generation += 1;
                inner.machine.channel_changed();
            }
            inner.settings = settings;
        });
        Ok(settings)
    }

    /// Checks the channel's feed. Never downloads or installs, except that under `on-quit`
    /// an offered update starts downloading, so it is ready when Papote quits.
    pub async fn check<R: Runtime>(&self, app: &AppHandle<R>) -> UpdateStatus {
        let (this, handle) = (self.clone(), app.clone());
        let fetch = move |channel| async move { this.fetch(&handle, channel).await };
        // Each repository is bounded by the limit on its own, so a mirror that hangs leaves
        // the next one its whole time.
        let tries = self
            .0
            .sources
            .as_ref()
            .map_or(1, |s| s.repositories.len())
            .max(1);
        let limit = CHECK_TIMEOUT.saturating_mul(u32::try_from(tries).unwrap_or(u32::MAX));
        self.check_with(app, limit, fetch).await
    }

    /// [`Self::check`] with the fetch and its limit given, so tests can make the feed hang or
    /// panic without a network. However the fetch ends (an answer, an error, a timeout, a
    /// panic), the machine leaves `checking`, so a later check is allowed.
    async fn check_with<R, F, Fut>(
        &self,
        app: &AppHandle<R>,
        limit: Duration,
        fetch: F,
    ) -> UpdateStatus
    where
        R: Runtime,
        F: FnOnce(UpdateChannel) -> Fut,
        Fut: Future<Output = Result<Option<(Update, Offered)>, String>>,
    {
        let (channel, generation, status) = {
            let mut inner = self.lock();
            if inner.machine.start_check() == CheckStart::Skip {
                return self.next_status(&mut inner);
            }
            let status = self.next_status(&mut inner);
            (inner.settings.channel, inner.generation, status)
        };
        self.tell(app, &status);
        log::info!(
            "checking for an update on the {channel:?} channel (running {})",
            self.0.version
        );

        let result = check_limit::bounded(limit, async move { fetch(channel).await }).await;
        let (auto_download, status) = {
            let mut inner = self.lock();
            if inner.generation != generation {
                return self.next_status(&mut inner);
            }
            match result {
                Ok(Some((update, offered))) => {
                    log::info!("update {} is offered", offered.version);
                    inner.machine.checked(Some(offered.clone()), now_ms());
                    inner.offered = Some((update, offered));
                    inner.installer = None;
                }
                Ok(None) => {
                    log::info!("Papote is up to date");
                    inner.machine.checked(None, now_ms());
                    inner.offered = None;
                }
                Err(message) => {
                    log::warn!("update check failed: {message}");
                    inner.machine.failed(message);
                }
            }
            let auto = inner.offered.is_some() && inner.settings.install == UpdateInstall::OnQuit;
            (auto, self.next_status(&mut inner))
        };
        self.tell(app, &status);
        if auto_download {
            // Under on-quit there is no other moment to download; the error, if any, shows.
            if let Ok(downloading) = self.download(app) {
                return downloading;
            }
        }
        // The same status as the event just sent, `seq` included.
        status
    }

    /// Asks the repositories' feeds in order ([`release_mirrors`]); `Ok(None)` when nothing
    /// newer is offered.
    async fn fetch<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        channel: UpdateChannel,
    ) -> Result<Option<(Update, Offered)>, String> {
        let sources = self.0.sources.clone()?;
        let sources = &sources;
        let ask = |base: String| async move { self.fetch_from(app, channel, sources, &base).await };
        release_mirrors::first_answer(&sources.repositories, CHECK_TIMEOUT, ask).await
    }

    /// Asks the feed of the repository at `base`, one of `sources`' repositories; an offer's
    /// installer address in a repository is moved onto `base`
    /// ([`update_offer::onto_repository`]).
    async fn fetch_from<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        channel: UpdateChannel,
        sources: &ReleaseSources,
        base: &str,
    ) -> Result<Option<(Update, Offered)>, String> {
        let feed = update_source::feed_url(base, channel)?;
        let updater = self.updater(app, feed, sources.installers.clone())?;
        let update = updater.check().await.map_err(|e| {
            log::warn!("update check error, full chain: {}", full_chain(&e));
            format!("Checking for a Papote update failed: {}", with_cause(&e))
        })?;
        let Some(mut update) = update else {
            return Ok(None);
        };
        let offered = accept(&self.0.version, sources, base, &mut update)?;
        Ok(Some((update, offered)))
    }

    /// Tauri's updater for `feed`, as every check builds it: bounded, given the redirect
    /// policy for the build's installers prefix `installers`, and stopping the sidecar before
    /// an installer runs.
    fn updater<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        feed: Url,
        installers: Option<String>,
    ) -> Result<Updater, String> {
        let sidecar = self.0.sidecar.clone();
        app.updater_builder()
            .endpoints(vec![feed])
            .map_err(|e| e.to_string())?
            // The request's own limit, so its connection is dropped too; `check_with` bounds
            // the whole check with the same limit whatever the updater does.
            .timeout(CHECK_TIMEOUT)
            // Kept by the update it returns, so its download follows the same policy: only
            // GitHub's redirect of a release asset to its asset host is followed.
            .configure_client(move |client| {
                client.redirect(download_redirect::policy(installers.clone()))
            })
            // Called on Windows just before the installer starts and the app exits: the
            // sidecar closes its database cleanly instead of being killed with the app.
            .on_before_exit(move || {
                tauri::async_runtime::block_on(sidecar.shutdown(STOP_WAIT));
            })
            .build()
            .map_err(|e| format!("Papote's updater could not start: {e}"))
    }

    /// `Ok` while the `updates` experimental flag is on, read from its file afresh; else the
    /// sentence the `update_*` commands answer.
    pub async fn require_enabled(&self) -> Result<(), String> {
        let this = self.clone();
        let on = tauri::async_runtime::spawn_blocking(move || this.0.flag.refresh())
            .await
            .unwrap_or(false);
        match on {
            true => Ok(()),
            false => Err(
                "Papote's updates are an experimental feature, off in Settings › Experimental."
                    .into(),
            ),
        }
    }

    /// Checks at start and daily while the settings say so and the `updates` flag is on: the
    /// flag turned on starts it as at start (a first check after [`FIRST_CHECK_DELAY`]), turned
    /// off stops it. Also reads the flag's file every [`experimental_flag::POLL`]. Runs for the
    /// app's life.
    pub fn schedule<R: Runtime>(&self, app: AppHandle<R>) {
        let this = self.clone();
        let mut on = self.0.flag.watch();
        tauri::async_runtime::spawn(async move {
            loop {
                if on.wait_for(|on| *on).await.is_err() {
                    return;
                }
                let mut first = true;
                loop {
                    let wait = if first {
                        FIRST_CHECK_DELAY
                    } else {
                        SCHEDULE_TICK
                    };
                    first = false;
                    tokio::select! {
                        () = tokio::time::sleep(wait) => {}
                        off = on.wait_for(|on| !*on) => match off {
                            Ok(_) => break,
                            Err(_) => return,
                        },
                    }
                    let due = {
                        let inner = this.lock();
                        inner.settings.check == UpdateCheck::StartAndDaily
                            && check_due(inner.machine.last_checked(), now_ms())
                    };
                    if due {
                        this.check(&app).await;
                    }
                }
            }
        });
        let this = self.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(experimental_flag::POLL).await;
                let read = this.clone();
                let _ = tauri::async_runtime::spawn_blocking(move || read.0.flag.refresh()).await;
            }
        });
    }
}

/// Vets what the feed read from `fetched` offered (see [`update_offer`]) and returns it as
/// [`Offered`]. An installer address in a repository is moved onto `fetched` first, so the
/// download comes from the repository that offered it; one under the installers prefix stays.
/// Tauri compared versions already; this does not rely on it (the feed is unsigned).
fn accept(
    running: &str,
    sources: &ReleaseSources,
    fetched: &str,
    update: &mut Update,
) -> Result<Offered, String> {
    let download_url = update_offer::onto_repository(&update.download_url, sources, fetched)?;
    let field = |key: &str| update.raw_json.get(key).and_then(|v| v.as_str());
    update_offer::vet_offer(
        running,
        Offer {
            feed_version: field("version"),
            version: &update.version,
            download_url: &download_url,
            base: fetched,
            installers: sources.installers.as_deref(),
        },
    )?;
    update.download_url = download_url;
    Ok(Offered {
        version: update.version.clone(),
        notes: update.body.clone().filter(|b| !b.trim().is_empty()),
        date: field("pub_date").map(str::to_string),
    })
}

#[path = "updater_install.rs"]
mod install;

#[cfg(test)]
#[path = "updater_tests.rs"]
mod tests;
