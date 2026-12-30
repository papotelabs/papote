//! Downloading a plugin's package from a source (wiki: Updates and distribution › Installing
//! from a source): the source is loaded and verified afresh ([`SourceClient::open`]), so an
//! install never trusts an index older than the metadata now served (a version yanked since the
//! last check, signatures expired since), then the package target is streamed through `tough`'s
//! `read_target`, which checks its length and SHA-256 against the signed targets as it arrives.
//!
//! A package whose signed length is over the cap is refused before a byte is fetched; one that
//! is not the file signed fails at its end, and the caller drops what was written.

use super::index::{IndexedFile, IndexedPlugin, plugins_of};
use super::problem::{SourceError, not_as_signed};
use super::{Address, SourceClient, SourceRequest, check_lasting, fingerprint};
use crate::repo::Repo;
use futures_util::StreamExt;
use std::collections::BTreeMap;
use std::path::Path;
use tokio::io::AsyncWriteExt;
use tough::{Repository, TargetName};

/// A source loaded and verified now: its plugins as its targets say, and what can be
/// downloaded from it.
#[derive(Debug)]
pub struct Opened {
    pub(super) repository: Repository,
    /// The fingerprint of the root the metadata verified against, after any rotation: what
    /// vouches for a package downloaded from it.
    pub root_fingerprint: String,
    /// Every plugin with an offered version on the channel asked for, by id.
    pub plugins: BTreeMap<String, IndexedPlugin>,
    pub(super) folder: bool,
}

/// Why a package could not be downloaded.
#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    /// Its signed length is over what a package may be.
    #[error("the package is {length} bytes, over the {limit} a package may be")]
    TooLarge {
        /// Its length, as signed.
        length: u64,
        /// The cap.
        limit: u64,
    },
    /// The source could not be read, or the bytes are not the file signed.
    #[error(transparent)]
    Source(#[from] SourceError),
    /// This machine could not write it.
    #[error("cannot write the package to {path}: {message}")]
    Local {
        /// Where it was being written.
        path: String,
        /// What failed.
        message: String,
    },
}

impl SourceClient {
    /// Loads and verifies the source as a check does (its expiry rules, its rollback state),
    /// without writing its index: the caller downloads from what it answers.
    pub async fn open(&self, req: SourceRequest<'_>) -> Result<Opened, SourceError> {
        let repository = match self.load(req, true).await {
            Ok(r) => r,
            Err(SourceError::Expired { message, .. }) => {
                let on = self.expired_on(req).await;
                return Err(SourceError::Expired { message, on });
            }
            Err(e) => return Err(e),
        };
        let folder = matches!(req.address, Address::Folder(_));
        if folder {
            check_lasting(&repository)?;
        }
        Ok(Opened {
            root_fingerprint: fingerprint(&repository.root().signed)
                .map_err(SourceError::Untrusted)?,
            plugins: plugins_of(&Repo::targets_of(&repository), req.channel),
            repository,
            folder,
        })
    }
}

impl Opened {
    /// Writes the target `file` to `to` (a new file), checked as it arrives; refused unread
    /// when its signed length is over `max`. The length is the one this repository signs, not
    /// `file`'s, which may come from an older index. On an error, `to` may hold part of it:
    /// the caller removes it.
    pub async fn download(
        &self,
        file: &IndexedFile,
        to: &Path,
        max: u64,
    ) -> Result<(), DownloadError> {
        let name = TargetName::new(file.target.as_str())
            .map_err(|e| SourceError::Untrusted(format!("{:?}: {e}", file.target)))?;
        let not_signed =
            || SourceError::Untrusted(format!("{} is not in its signed targets", file.target));
        let length = self
            .repository
            .targets()
            .signed
            .targets
            .get(&name)
            .ok_or_else(not_signed)?
            .length;
        if length > max {
            return Err(DownloadError::TooLarge { length, limit: max });
        }
        let stream = self
            .repository
            .read_target(&name)
            .await
            .map_err(|e| SourceError::from_tuf(&e))?
            .ok_or_else(not_signed)?;
        let local = |e: std::io::Error| DownloadError::Local {
            path: to.display().to_string(),
            message: e.to_string(),
        };
        let mut out = tokio::fs::File::create_new(to).await.map_err(local)?;
        let mut stream = Box::pin(stream);
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| arriving(&e))?;
            out.write_all(&chunk).await.map_err(local)?;
        }
        out.flush().await.map_err(local)?;
        out.sync_all().await.map_err(local)?;
        Ok(())
    }
}

/// The class of an error while the package arrives: one that is not the file signed (see
/// [`not_as_signed`]) is said as such.
fn arriving(e: &tough::error::Error) -> SourceError {
    match not_as_signed(e) {
        true => SourceError::Untrusted(format!("the package is not the file signed: {e}")),
        false => SourceError::from_tuf(e),
    }
}

#[cfg(test)]
#[path = "download_tests.rs"]
mod tests;
