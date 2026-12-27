//! What a CLI provider holds for all its segments: its [`Config`], the segments running now,
//! the process slots and the MCP endpoint.

use crate::cli::{ByOrder, Cli, CliEndpoint};
use crate::running::Running;
use crate::slots::Slots;
use papote_core::process_owners::ProcessOwners;
use papote_core::provider::{ProviderError, ProviderErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::OnceCell;

/// How the provider runs its CLI. The start and idle timeouts and the memory cap are the
/// workspace's settings, read at each segment ([`papote_core::outside::SegmentRequest::limits`]).
#[derive(Debug, Clone)]
pub struct Config {
    /// The CLI found at launch; `None`: every turn fails, saying to install it.
    pub program: Option<PathBuf>,
    /// The app's data folder: each segment's files go under `<provider id>/runs/` in it, and
    /// the scratch folder under `<provider id>/home/`.
    pub data_dir: PathBuf,
    /// Where each segment's process is registered as its conversation's, for the Monitor
    /// plugin; a detached one by default.
    pub owners: Arc<ProcessOwners>,
}

impl Config {
    /// A configuration for `program`, its processes registered nowhere anyone reads.
    pub fn new(program: Option<PathBuf>, data_dir: PathBuf) -> Self {
        Self {
            program,
            data_dir,
            owners: ProcessOwners::detached(),
        }
    }

    /// The same, its processes registered in `owners` (the server's).
    pub fn with_owners(mut self, owners: Arc<ProcessOwners>) -> Self {
        self.owners = owners;
        self
    }
}

/// Where the segments' files of the CLI `id` are.
pub fn runs_dir(data_dir: &Path, id: &str) -> PathBuf {
    data_dir.join(id).join("runs")
}

/// What the segments of one CLI provider share.
pub struct Shared<C: Cli> {
    /// How the CLI runs.
    pub config: Config,
    /// The segments running now, by conversation.
    pub running: Arc<Running>,
    /// The conversations with a CLI process, at most the workspace's limit.
    pub slots: Arc<Slots>,
    endpoint: OnceCell<Arc<CliEndpoint<C>>>,
    swept: OnceCell<()>,
}

impl<C: Cli> Shared<C> {
    /// Nothing running yet.
    pub fn new(config: Config) -> Self {
        let running = Arc::new(Running::new(config.owners.clone()));
        Self {
            config,
            running,
            slots: Arc::default(),
            endpoint: OnceCell::new(),
            swept: OnceCell::new(),
        }
    }

    /// The folder of the segments' files.
    pub fn runs_dir(&self) -> PathBuf {
        runs_dir(&self.config.data_dir, C::ID)
    }

    /// The MCP endpoint, started on the first segment.
    pub async fn endpoint(&self) -> Result<Arc<CliEndpoint<C>>, ProviderError> {
        self.endpoint
            .get_or_try_init(|| CliEndpoint::<C>::serve(ByOrder::default()))
            .await
            .cloned()
            .map_err(|e| {
                let said = format!(
                    "Papote's tool endpoint for {} could not start: {e}",
                    C::LABEL
                );
                ProviderError::new(ProviderErrorKind::Unavailable, said)
            })
    }

    /// Removes the segment files a crash left, once, before the first segment writes its own;
    /// the files of a segment running now are left alone.
    pub async fn sweep_once(&self) {
        let runs = self.runs_dir();
        self.swept
            .get_or_init(|| async {
                sweep(&runs, |name| self.running.owns_file(name)).await;
            })
            .await;
    }
}

/// Removes the files in `runs` that no segment running now owns (`live` says so of a file's
/// name); a folder never made is nothing to sweep.
pub(crate) async fn sweep(runs: &Path, live: impl Fn(&str) -> bool) {
    let Ok(mut entries) = tokio::fs::read_dir(runs).await else {
        return;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let owned = entry.file_name().to_str().is_some_and(&live);
        if !owned && entry.file_type().await.is_ok_and(|t| t.is_file()) {
            let _ = tokio::fs::remove_file(entry.path()).await;
        }
    }
}

#[cfg(test)]
#[path = "shared_tests.rs"]
mod tests;
