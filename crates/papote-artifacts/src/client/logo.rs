//! A plugin's logo from a source (wiki: Updates and distribution › The index of a source): the
//! target its verified index names, fetched only when a card asks for it, checked against the
//! length and SHA-256 the signed targets gave, and kept in `plugin-sources/<id>/logos/<sha256>`
//! so it is fetched once.
//!
//! The index is what vouches for the logo: a file whose length or SHA-256 differs is refused and
//! never kept, and a kept file is checked again when it is read, so a damaged copy is fetched
//! again rather than shown.

use super::index::{IndexedFile, hex};
use super::problem::SourceError;
use super::{Address, SourceClient};
use crate::names::{TargetPath, check_segment, parse_target};
use futures_util::StreamExt;
use std::path::{Path, PathBuf};
use tough::{FilesystemTransport, Transport};

/// The folder of the logos kept, in a source's state folder.
pub const LOGOS_FOLDER: &str = "logos";

impl SourceClient {
    /// The bytes of the logo `file` of the source at `address`, from its state folder when kept
    /// there, else fetched, checked and kept. Refused (`untrusted`) when the index says it is
    /// over `max` bytes or the bytes are not the ones it names; `unreachable` when it cannot be
    /// fetched. A copy that cannot be kept is still answered.
    pub async fn logo(
        &self,
        address: &Address,
        state_dir: &Path,
        file: &IndexedFile,
        max: u64,
    ) -> Result<Vec<u8>, SourceError> {
        let kept = kept_path(state_dir, file)?;
        if file.length > max {
            return Err(SourceError::Untrusted(format!(
                "its logo is {} bytes, over {max}",
                file.length
            )));
        }
        if let Some(bytes) = read_kept(&kept, file).await {
            return Ok(bytes);
        }
        let bytes = self.fetch(address, file).await?;
        keep(&kept, &bytes).await;
        Ok(bytes)
    }

    async fn fetch(&self, address: &Address, file: &IndexedFile) -> Result<Vec<u8>, SourceError> {
        let (_, targets) = address.bases()?;
        let url = targets.join(&file.target).map_err(|e| {
            SourceError::Untrusted(format!("the target {:?} is not a path: {e}", file.target))
        })?;
        let unreachable = |e: tough::TransportError| SourceError::Unreachable(e.to_string());
        let mut stream = match address {
            Address::Https(_) => self.https.fetch(url).await.map_err(unreachable)?,
            Address::Folder(_) => FilesystemTransport.fetch(url).await.map_err(unreachable)?,
        };
        let mut bytes = Vec::new();
        while let Some(chunk) = stream.next().await {
            bytes.extend_from_slice(&chunk.map_err(unreachable)?);
            if bytes.len() as u64 > file.length {
                return Err(mismatch(file));
            }
        }
        match matches(&bytes, file) {
            true => Ok(bytes),
            false => Err(mismatch(file)),
        }
    }
}

/// The logo kept only, without fetching: for a source that cannot be read now.
pub async fn kept_logo(state_dir: &Path, file: &IndexedFile) -> Option<Vec<u8>> {
    read_kept(&kept_path(state_dir, file).ok()?, file).await
}

/// `<state_dir>/logos/<sha256>`, once the target is checked to be a plugin's file and the
/// SHA-256 to be one (it names the file kept).
fn kept_path(state_dir: &Path, file: &IndexedFile) -> Result<PathBuf, SourceError> {
    let refused = || SourceError::Untrusted(format!("{:?} is not a plugin's logo", file.target));
    match parse_target(&file.target) {
        Some(TargetPath::Plugin { file: name, .. }) => {
            check_segment("The logo", &name).map_err(|_| refused())?;
        }
        _ => return Err(refused()),
    }
    let sha = &file.sha256;
    if sha.len() != 64
        || !sha
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(refused());
    }
    Ok(state_dir.join(LOGOS_FOLDER).join(sha))
}

async fn read_kept(path: &Path, file: &IndexedFile) -> Option<Vec<u8>> {
    let bytes = tokio::fs::read(path).await.ok()?;
    matches(&bytes, file).then_some(bytes)
}

/// Writes the logo beside its place, then renames it over, so a reader never sees half. A
/// failure is not an error: the logo is fetched again next time.
async fn keep(path: &Path, bytes: &[u8]) {
    let Some(dir) = path.parent() else { return };
    let tmp = path.with_extension("tmp");
    let written = async {
        tokio::fs::create_dir_all(dir).await?;
        tokio::fs::write(&tmp, bytes).await?;
        tokio::fs::rename(&tmp, path).await
    };
    if written.await.is_err() {
        let _ = tokio::fs::remove_file(&tmp).await;
    }
}

fn matches(bytes: &[u8], file: &IndexedFile) -> bool {
    let sum = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, bytes);
    bytes.len() as u64 == file.length && hex(sum.as_ref()) == file.sha256
}

fn mismatch(file: &IndexedFile) -> SourceError {
    SourceError::Untrusted(format!(
        "{} is not the file its signed metadata names",
        file.target
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::transport::HttpsTransport;

    fn client() -> SourceClient {
        SourceClient::new(HttpsTransport::new("Papote/test").unwrap())
    }

    /// A folder repository holding `bytes` as plugin `notes` 1.0.0's logo; its index entry.
    fn repo(dir: &Path, bytes: &[u8]) -> (Address, IndexedFile) {
        let target = "plugins/notes/1.0.0/logo.png";
        let path = dir.join("repo/targets").join(target);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        let sum = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, bytes);
        let file = IndexedFile {
            target: target.into(),
            length: bytes.len() as u64,
            sha256: hex(sum.as_ref()),
        };
        (Address::Folder(dir.join("repo")), file)
    }

    #[tokio::test]
    async fn a_logo_is_fetched_checked_and_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let (address, file) = repo(tmp.path(), b"\x89PNG logo");
        let state = tmp.path().join("state");
        let got = client().logo(&address, &state, &file, 1024).await.unwrap();
        assert_eq!(got, b"\x89PNG logo");
        assert_eq!(kept_logo(&state, &file).await.unwrap(), got);

        // Kept: the repository is no longer read.
        std::fs::remove_dir_all(tmp.path().join("repo")).unwrap();
        let again = client().logo(&address, &state, &file, 1024).await.unwrap();
        assert_eq!(again, got);
    }

    #[tokio::test]
    async fn a_logo_that_is_not_the_one_signed_is_refused_and_not_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let (address, mut file) = repo(tmp.path(), b"\x89PNG logo");
        file.sha256 = "0".repeat(64);
        let state = tmp.path().join("state");
        let e = client().logo(&address, &state, &file, 1024).await;
        assert!(matches!(e, Err(SourceError::Untrusted(_))), "{e:?}");
        assert!(!state.join(LOGOS_FOLDER).join(&file.sha256).exists());

        let (_, mut longer) = repo(tmp.path(), b"\x89PNG logo");
        longer.length = 3;
        let e = client().logo(&address, &state, &longer, 1024).await;
        assert!(matches!(e, Err(SourceError::Untrusted(_))), "{e:?}");
    }

    #[tokio::test]
    async fn a_logo_over_the_cap_or_outside_the_layout_is_refused_unread() {
        let tmp = tempfile::tempdir().unwrap();
        let (address, file) = repo(tmp.path(), b"\x89PNG logo");
        let state = tmp.path().join("state");
        let e = client().logo(&address, &state, &file, 3).await;
        assert!(matches!(e, Err(SourceError::Untrusted(_))), "{e:?}");

        for target in ["plugins/notes/1.0.0/../../x.png", "papote/1.0.0/a.png"] {
            let odd = IndexedFile {
                target: target.into(),
                ..file.clone()
            };
            let e = client().logo(&address, &state, &odd, 1024).await;
            assert!(
                matches!(e, Err(SourceError::Untrusted(_))),
                "{target}: {e:?}"
            );
        }
    }
}
