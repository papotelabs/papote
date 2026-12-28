//! Downloading and installing the update [`Updates`] holds: a download bounded by
//! [`download_guard`] and kept only once the updater verified its signature, an install on
//! the person's word or, under `on-quit`, as Papote quits.

use super::{Inner, Updates};
use crate::download_guard;
use crate::error_chain::{full_chain, with_cause};
use crate::update_offer;
use crate::update_settings::UpdateInstall;
use crate::update_state::{
    NOTHING_TO_DOWNLOAD, NOTHING_TO_INSTALL, Offered, UpdateStatus, worth_reporting,
};
use std::sync::Arc;
use tauri::{AppHandle, Runtime};
use tauri_plugin_updater::Update;

impl Updates {
    /// Starts downloading the update offered; progress and the end come as events.
    pub fn download<R: Runtime>(&self, app: &AppHandle<R>) -> Result<UpdateStatus, String> {
        let mut inner = self.lock();
        let (update, offered) = inner.offered.clone().ok_or(NOTHING_TO_DOWNLOAD)?;
        let sources = self.0.sources.as_ref().map_err(Clone::clone)?;
        // Vetted when offered too (and moved onto the repository whose feed offered it);
        // vetted again here, the last moment before bytes come in.
        update_offer::vet_installer_url_in(&update.download_url, sources, &update.version)?;
        inner.machine.start_download()?;
        let task = self
            .clone()
            .run_download(app.clone(), update, offered, inner.generation);
        inner.download = Some(tauri::async_runtime::spawn(task));
        let status = self.next_status(&mut inner);
        drop(inner);
        self.tell(app, &status);
        Ok(status)
    }

    /// The download task: reports progress, then keeps the verified installer or the error.
    /// However the download ends (an answer, an error, a bound of [`download_guard`]), the
    /// machine leaves `downloading`. Its news is dropped once `generation` is outdated (a
    /// cancel, a new channel).
    pub(super) async fn run_download<R: Runtime>(
        self,
        app: AppHandle<R>,
        update: Update,
        offered: Offered,
        generation: u64,
    ) {
        log::info!("downloading Papote {}", offered.version);
        let (mut meter, watch) = download_guard::watch();
        let progress = |chunk: usize, total: Option<u64>| {
            let before = meter.done();
            let done = meter.chunk(chunk, total);
            if worth_reporting(before, done, total) {
                self.change_if_current(&app, generation, |inner| {
                    inner.machine.progress(done, total);
                });
            }
        };
        let result = watch.run(update.download(progress, || {})).await;
        self.change_if_current(&app, generation, |inner| {
            inner.download = None;
            match result {
                Ok(Ok(bytes)) => {
                    log::info!(
                        "downloaded Papote {} ({} bytes)",
                        offered.version,
                        bytes.len()
                    );
                    inner.installer = Some(Arc::new(bytes));
                    inner.machine.downloaded(offered.notes);
                }
                Ok(Err(e)) => {
                    log::warn!("download error, full chain: {}", full_chain(&e));
                    inner.machine.failed(format!(
                        "Downloading Papote {} failed: {}",
                        offered.version,
                        with_cause(&e)
                    ));
                }
                Err(why) => {
                    log::warn!("download stopped: {why}");
                    inner.machine.failed(format!(
                        "Downloading Papote {} was stopped: {why}.",
                        offered.version
                    ));
                }
            }
        });
    }

    /// Cancels a running download; the update stays offered.
    pub fn cancel<R: Runtime>(&self, app: &AppHandle<R>) -> UpdateStatus {
        self.change(app, |inner| {
            if let Some(task) = inner.download.take() {
                task.abort();
                // A task that already finished its download, and waits for the lock, would
                // otherwise still mark it ready (and forget a later download's handle).
                inner.generation += 1;
                if let Some((_, offered)) = inner.offered.clone() {
                    inner.machine.cancelled(offered);
                }
            }
        })
    }

    /// Installs the downloaded update: stops the sidecar, runs the installer and restarts.
    /// Returns only when the install could not start.
    pub async fn install<R: Runtime>(&self, app: &AppHandle<R>) -> Result<UpdateStatus, String> {
        let (update, bytes) = {
            let mut inner = self.lock();
            inner.machine.can_install()?;
            let ready = inner.ready_installer().ok_or(NOTHING_TO_INSTALL)?;
            // From here a second click, or the exit hook, is refused until this one fails.
            inner.machine.start_install()?;
            ready
        };
        log::info!("installing the downloaded update");
        let installed =
            tauri::async_runtime::spawn_blocking(move || update.install(bytes.as_slice()))
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r.map_err(|e| e.to_string()));
        match installed {
            // On Windows the installer has taken over and this process has exited; elsewhere
            // the files are replaced and the new version starts.
            Ok(()) => app.restart(),
            Err(e) => Ok(self.install_failed(app, &e)),
        }
    }

    /// The install failed with `error`, Papote still running. On Windows the updater stopped
    /// the sidecar just before it tried the installer (`on_before_exit`): it is started again,
    /// or Papote would stay without a backend, Retry doing nothing, until restarted.
    pub(super) fn install_failed<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        error: &str,
    ) -> UpdateStatus {
        log::warn!("install failed: {error}");
        // `resume` does nothing for a held-back sidecar (remote backend: no program to start).
        if self.0.sidecar.resume() {
            log::info!("starting papote-server again after the failed install");
        }
        self.change(app, |inner| {
            inner
                .machine
                .failed(format!("Installing Papote's update failed: {error}."));
        })
    }

    /// At exit, under `on-quit`, installs a downloaded update. Blocking; called from the
    /// event loop once the sidecar is stopped. On Windows it does not return when it works.
    pub fn install_on_quit(&self) {
        // Off in Settings › Experimental: Papote quits as it is.
        if !self.0.flag.refresh() {
            return;
        }
        let ready = {
            let mut inner = self.lock();
            if inner.settings.install != UpdateInstall::OnQuit
                || inner.machine.can_install().is_err()
            {
                return;
            }
            let ready = inner.ready_installer();
            ready.filter(|_| inner.machine.start_install().is_ok())
        };
        if let Some((update, bytes)) = ready
            && let Err(e) = update.install(bytes.as_slice())
        {
            log::warn!("installing the update on quit failed: {e}");
            eprintln!("papote-app: installing the update on quit failed: {e}");
        }
    }
}

impl Inner {
    /// The update offered and its downloaded installer, when both are in hand.
    pub(super) fn ready_installer(&self) -> Option<(Update, Arc<Vec<u8>>)> {
        let (update, _) = self.offered.as_ref()?;
        Some((update.clone(), self.installer.clone()?))
    }
}
