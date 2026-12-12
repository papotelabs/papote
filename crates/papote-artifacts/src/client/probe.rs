//! Looking at a repository before it is added as a source (wiki: Updates and distribution ›
//! Trust, fingerprint and badges): its first root, fetched from `<address>/metadata/1.root.json`
//! (trust on first use) or given by the person, read for its fingerprint, version and expiry;
//! then a trial load against that root, so the form can say whether the repository verifies.
//!
//! **Nothing is kept:** the trial load uses a throwaway state folder, removed after, and no
//! index is written. The person confirms the fingerprint; only then is the root saved.

use super::problem::SourceError;
use super::transport::HttpsTransport;
use super::{Address, SourceClient, SourceRequest, fingerprint};
use crate::record::Channel;
use futures_util::StreamExt;
use tough::schema::{Root, Signed};
use tough::{Transport, TransportErrorKind};

/// The anchor of a TUF repository: its first root, under `metadata/`.
pub const FIRST_ROOT: &str = "1.root.json";
/// The largest root read, as `tough`'s default limit for a root.
pub const MAX_ROOT_BYTES: usize = 1024 * 1024;

/// What a root says, read but not verified: what the person is shown to confirm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootInfo {
    /// [`super::root_fingerprint`]: names its targets key.
    pub fingerprint: String,
    /// Its version (1 for a repository's first root).
    pub version: u64,
    /// When it expires.
    pub expires: jiff::Timestamp,
}

/// Why a root could not be had.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RootFetchError {
    /// The address could not be read: DNS, connection, TLS, timeout, an HTTP error, a folder
    /// that is not there.
    #[error("{0}")]
    Unreachable(String),
    /// It was read, but holds no root: no `metadata/1.root.json`, or a file that is not one.
    #[error("{0}")]
    NotARepository(String),
}

/// The fingerprint, version and expiry of the `root.json` text `bytes`.
pub fn read_root(bytes: &[u8]) -> Result<RootInfo, RootFetchError> {
    let not_root = |e: String| RootFetchError::NotARepository(e);
    if bytes.len() > MAX_ROOT_BYTES {
        return Err(not_root(format!(
            "the root is over {MAX_ROOT_BYTES} bytes: not a TUF root.json"
        )));
    }
    let root: Signed<Root> =
        serde_json::from_slice(bytes).map_err(|e| not_root(format!("not a TUF root.json: {e}")))?;
    Ok(RootInfo {
        fingerprint: fingerprint(&root.signed).map_err(not_root)?,
        version: root.signed.version.get(),
        expires: root.signed.expires,
    })
}

impl SourceClient {
    /// The repository's first root, `<address>/metadata/1.root.json`, as served now.
    pub async fn fetch_root(&self, address: &Address) -> Result<Vec<u8>, RootFetchError> {
        match address {
            Address::Https(url) => fetch_https(&self.https, url).await,
            Address::Folder(dir) => fetch_folder(dir).await,
        }
    }

    /// Loads the repository at `address` against `root` as a check would (its expiry rules),
    /// with a throwaway state folder, and answers how many plugins it offers on `channel`.
    /// Nothing of it is kept.
    pub async fn try_load(
        &self,
        address: &Address,
        root: &[u8],
        channel: Channel,
    ) -> Result<usize, SourceError> {
        let local =
            |e: String| SourceError::Unreachable(format!("this computer's copy of it: {e}"));
        let scratch = tokio::task::spawn_blocking(tempfile::tempdir)
            .await
            .map_err(|e| local(e.to_string()))?
            .map_err(|e| local(e.to_string()))?;
        let opened = self
            .open(SourceRequest {
                address,
                root,
                state_dir: scratch.path(),
                channel,
            })
            .await;
        let count = opened.map(|o| super::index::offered_count(&o.plugins));
        // Removing it is file IO: off the async threads. A failure leaves a temporary folder.
        let _ = tokio::task::spawn_blocking(move || drop(scratch)).await;
        count
    }
}

/// The root in folder `dir`, read no further than [`MAX_ROOT_BYTES`]: a share the person
/// points at could hold a file of any size there.
async fn fetch_folder(dir: &std::path::Path) -> Result<Vec<u8>, RootFetchError> {
    use tokio::io::AsyncReadExt as _;
    let shown = dir.display();
    match tokio::fs::metadata(dir).await {
        Ok(m) if m.is_dir() => {}
        Ok(_) => {
            return Err(RootFetchError::NotARepository(format!(
                "{shown} is a file, not a folder"
            )));
        }
        Err(e) => return Err(RootFetchError::Unreachable(format!("{shown}: {e}"))),
    }
    let path = dir.join("metadata").join(FIRST_ROOT);
    let unreachable =
        |e: std::io::Error| RootFetchError::Unreachable(format!("{}: {e}", path.display()));
    let file = match tokio::fs::File::open(&path).await {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(RootFetchError::NotARepository(format!(
                "{shown} holds no metadata/{FIRST_ROOT}: it is not a repository"
            )));
        }
        Err(e) => return Err(unreachable(e)),
    };
    let mut bytes = Vec::new();
    // One byte over the cap is enough to know the file is too large.
    file.take(MAX_ROOT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .await
        .map_err(unreachable)?;
    if bytes.len() > MAX_ROOT_BYTES {
        return Err(RootFetchError::NotARepository(format!(
            "{} is over {MAX_ROOT_BYTES} bytes: not a TUF root.json",
            path.display()
        )));
    }
    Ok(bytes)
}

async fn fetch_https(https: &HttpsTransport, base: &url::Url) -> Result<Vec<u8>, RootFetchError> {
    let url = base
        .join(&format!("metadata/{FIRST_ROOT}"))
        .map_err(|e| RootFetchError::Unreachable(format!("{base} cannot be read: {e}")))?;
    let shown = url.to_string();
    let mut stream = https.fetch(url).await.map_err(|e| match e.kind() {
        TransportErrorKind::FileNotFound => RootFetchError::NotARepository(format!(
            "{shown} is not there: the address is not a repository"
        )),
        _ => RootFetchError::Unreachable(with_cause(&e)),
    })?;
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| RootFetchError::Unreachable(with_cause(&e)))?;
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX_ROOT_BYTES {
            return Err(RootFetchError::NotARepository(format!(
                "{shown} is over {MAX_ROOT_BYTES} bytes: not a TUF root.json"
            )));
        }
    }
    Ok(bytes)
}

/// An error's text ending with its innermost cause, which says what failed (DNS, TLS, refused).
fn with_cause(e: &(dyn std::error::Error + 'static)) -> String {
    let mut inner = e;
    while let Some(next) = inner.source() {
        inner = next;
    }
    let (top, last) = (e.to_string(), inner.to_string());
    match top.contains(&last) {
        true => top,
        false => format!("{top}: {last}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_a_root_is_said_so() {
        for bytes in [&b"{}"[..], b"not json", &vec![b' '; MAX_ROOT_BYTES + 1]] {
            assert!(matches!(
                read_root(bytes),
                Err(RootFetchError::NotARepository(_))
            ));
        }
    }

    #[tokio::test]
    async fn a_folder_that_is_gone_is_unreachable_and_one_without_a_root_is_no_repository() {
        let tmp = tempfile::tempdir().unwrap();
        let client = SourceClient::new(HttpsTransport::new("Papote/test").unwrap());
        let gone = Address::Folder(tmp.path().join("gone"));
        assert!(matches!(
            client.fetch_root(&gone).await,
            Err(RootFetchError::Unreachable(_))
        ));
        let empty = Address::Folder(tmp.path().to_path_buf());
        assert!(matches!(
            client.fetch_root(&empty).await,
            Err(RootFetchError::NotARepository(_))
        ));
    }

    #[tokio::test]
    async fn a_folder_root_over_the_cap_is_refused_as_it_is_read() {
        let tmp = tempfile::tempdir().unwrap();
        let metadata = tmp.path().join("metadata");
        std::fs::create_dir(&metadata).unwrap();
        std::fs::write(metadata.join(FIRST_ROOT), vec![b' '; MAX_ROOT_BYTES + 1]).unwrap();
        let client = SourceClient::new(HttpsTransport::new("Papote/test").unwrap());
        let folder = Address::Folder(tmp.path().to_path_buf());
        assert!(matches!(
            client.fetch_root(&folder).await,
            Err(RootFetchError::NotARepository(_))
        ));
    }
}
