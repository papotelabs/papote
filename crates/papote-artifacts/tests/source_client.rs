//! The reader of a plugin source against a repository `papote-publish` made: from a folder and
//! over http from a server on 127.0.0.1 (the https transport takes plain http from loopback
//! only when made for tests). Expiry is enforced over the network and not for a folder; a wrong
//! root, a rollback and an unreachable address each give their class.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

// Shared with the other test files; this one uses the key and zip helpers.
#[allow(dead_code)]
mod common;

use common::{make_key, one_key_for_all, zip};
use jiff::{SignedDuration, Timestamp};
use papote_artifacts::client::index::INDEX_FILE;
use papote_artifacts::client::problem::SourceError;
use papote_artifacts::client::transport::HttpsTransport;
use papote_artifacts::client::{
    Address, SourceClient, SourceRequest, read_index, root_fingerprint,
};
use papote_artifacts::ops;
use papote_artifacts::ops_plugin::{PluginChecks, add_plugin};
use papote_artifacts::record::Channel;
use papote_artifacts::repo::{Keys, Repo};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tough::editor::RepositoryEditor;
use tough::key_source::{KeySource, LocalKeySource};

/// A repository with `wiki` 1.0.0 on stable and 1.1.0 on beta, its key, and its root.
struct Setup {
    tmp: TempDir,
    repo: Repo,
    key: PathBuf,
    keys: Keys,
    root: Vec<u8>,
}

impl Setup {
    async fn new() -> Setup {
        let tmp = tempfile::tempdir().unwrap();
        let key = make_key(tmp.path(), "all");
        let repo = Repo::at(&tmp.path().join("repo")).unwrap();
        ops::init(&repo, &one_key_for_all(&key)).await.unwrap();
        let keys = Keys::read(&repo, std::slice::from_ref(&key)).await.unwrap();
        let s = Setup {
            root: std::fs::read(repo.root_path()).unwrap(),
            tmp,
            repo,
            key,
            keys,
        };
        s.publish("1.0.0", Channel::Stable).await;
        s.publish("1.1.0", Channel::Beta).await;
        s
    }

    async fn publish(&self, version: &str, channel: Channel) {
        let manifest = serde_json::json!({
            "id": "wiki", "name": "Wiki", "version": version, "api": 1,
            "description": "Pages for the team", "keywords": ["docs"],
            "publisher": { "name": "Acme" },
        });
        let dir = self.tmp.path().join(format!("zip-{version}"));
        std::fs::create_dir_all(&dir).unwrap();
        let text = manifest.to_string();
        let package = zip(&dir, "wiki.zip", &[("plugin.json", text.as_bytes())]);
        add_plugin(
            &self.repo,
            &self.keys,
            &package,
            channel,
            &PluginChecks::default(),
            false,
        )
        .await
        .unwrap();
    }

    fn state(&self, name: &str) -> PathBuf {
        self.tmp.path().join("state").join(name)
    }

    fn folder(&self) -> Address {
        Address::Folder(self.repo.dir().to_path_buf())
    }

    async fn read(
        &self,
        address: &Address,
        root: &[u8],
        state: &Path,
        channel: Channel,
    ) -> Result<papote_artifacts::client::index::SourceIndex, SourceError> {
        let https = HttpsTransport::allowing_loopback_http("Papote/test").unwrap();
        SourceClient::new(https)
            .refresh(SourceRequest {
                address,
                root,
                state_dir: state,
                channel,
            })
            .await
    }

    /// Re-signs the metadata with every version bumped, the timestamp expiring at `timestamp`
    /// and the targets at `targets`, as a publisher who let them lapse would leave them.
    async fn resign(&self, timestamp: Timestamp, targets: Timestamp) {
        let repository = self.repo.load().await.unwrap();
        let next = |v: NonZeroU64| v.checked_add(1).unwrap();
        let (t, sn, ts) = (
            next(repository.targets().signed.version),
            next(repository.snapshot().signed.version),
            next(repository.timestamp().signed.version),
        );
        let mut editor = RepositoryEditor::from_repo(self.repo.root_path(), repository)
            .await
            .unwrap();
        editor
            .targets_version(t)
            .unwrap()
            .targets_expires(targets)
            .unwrap()
            .snapshot_version(sn)
            .snapshot_expires(timestamp)
            .timestamp_version(ts)
            .timestamp_expires(timestamp);
        let keys: Vec<Box<dyn KeySource>> = vec![Box::new(LocalKeySource {
            path: self.key.clone(),
        })];
        let signed = editor.sign(&keys).await.unwrap();
        signed.write(self.repo.metadata_dir()).await.unwrap();
    }
}

fn days(n: i64) -> Timestamp {
    Timestamp::now() + SignedDuration::from_hours(24 * n)
}

/// Serves `dir` over plain http on 127.0.0.1 until the test ends: GET only, a missing file is
/// a 404. Returns the base address.
async fn serve(dir: PathBuf) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let dir = dir.clone();
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut buf = [0u8; 1024];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => request.extend_from_slice(&buf[..n]),
                    }
                }
                let line = String::from_utf8_lossy(&request).to_string();
                let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
                let file = path
                    .trim_start_matches('/')
                    .split('/')
                    .filter(|p| !p.is_empty() && *p != "..")
                    .fold(dir, |d, p| d.join(p));
                let (status, body) = match tokio::fs::read(&file).await {
                    Ok(bytes) if file.is_file() => ("200 OK", bytes),
                    _ => ("404 Not Found", Vec::new()),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(&body).await;
            });
        }
    });
    format!("http://127.0.0.1:{port}")
}

#[tokio::test]
async fn a_folder_is_read_indexed_and_kept() {
    let s = Setup::new().await;
    let state = s.state("folder");
    let index = s
        .read(&s.folder(), &s.root, &state, Channel::Stable)
        .await
        .unwrap();
    assert_eq!(index.plugin_count(), 1);
    let wiki = &index.plugins["wiki"];
    assert_eq!(wiki.versions.len(), 1, "stable sees no beta");
    let v = &wiki.versions[0];
    assert_eq!(v.version, "1.0.0");
    assert_eq!(v.card.name.as_deref(), Some("Wiki"));
    assert_eq!(v.card.description.as_deref(), Some("Pages for the team"));
    assert_eq!(v.card.publisher.as_deref(), Some("Acme"));
    assert!(v.published.is_some());
    assert!(index.made_on.is_some(), "a folder says when it was made");
    assert_eq!(
        index.root_fingerprint,
        root_fingerprint(&s.root).unwrap(),
        "the root as loaded is the one trusted"
    );
    assert_eq!(read_index(&state).await, Some(index));
    assert!(!state.join(format!("{INDEX_FILE}.tmp")).exists());

    let beta = s
        .read(&s.folder(), &s.root, &state, Channel::Beta)
        .await
        .unwrap();
    let versions: Vec<_> = beta.plugins["wiki"]
        .versions
        .iter()
        .map(|v| v.version.as_str())
        .collect();
    assert_eq!(versions, ["1.1.0", "1.0.0"], "beta sees stable too");
}

#[tokio::test]
async fn a_repository_is_read_over_http_and_a_yank_hides_a_version() {
    let s = Setup::new().await;
    let address = Address::url(&serve(s.repo.dir().to_path_buf()).await).unwrap();
    let state = s.state("http");
    let index = s
        .read(&address, &s.root, &state, Channel::Beta)
        .await
        .unwrap();
    assert_eq!(index.plugins["wiki"].versions.len(), 2);
    assert_eq!(index.made_on, None, "only a folder says when it was made");

    ops::yank(&s.repo, &s.keys, "plugins/wiki/1.1.0")
        .await
        .unwrap();
    let index = s
        .read(&address, &s.root, &state, Channel::Beta)
        .await
        .unwrap();
    assert_eq!(index.plugins["wiki"].versions[0].version, "1.0.0");
    assert_eq!(index.plugins["wiki"].yanked, ["1.1.0"]);
}

#[tokio::test]
async fn expiry_is_enforced_over_the_network_and_not_for_a_folder() {
    let s = Setup::new().await;
    let address = Address::url(&serve(s.repo.dir().to_path_buf()).await).unwrap();
    s.resign(days(-1), days(30)).await;

    let err = s
        .read(&address, &s.root, &s.state("http"), Channel::Stable)
        .await
        .unwrap_err();
    let SourceError::Expired { on: Some(on), .. } = err else {
        panic!("{err:?}");
    };
    let lapsed = (days(-1) - on).get_seconds().abs();
    assert!(lapsed < 120, "the date is the timestamp's expiry: {on}");

    let index = s
        .read(&s.folder(), &s.root, &s.state("folder"), Channel::Stable)
        .await
        .unwrap();
    assert_eq!(
        index.plugin_count(),
        1,
        "a folder is not on the 7-day clock"
    );

    // A folder's targets still expire.
    s.resign(days(-1), days(-2)).await;
    let err = s
        .read(&s.folder(), &s.root, &s.state("folder"), Channel::Stable)
        .await
        .unwrap_err();
    assert!(
        matches!(err, SourceError::Expired { on: Some(_), .. }),
        "{err:?}"
    );
}

#[tokio::test]
async fn another_root_is_untrusted() {
    let s = Setup::new().await;
    let other = Setup::new().await;
    let err = s
        .read(&s.folder(), &other.root, &s.state("x"), Channel::Stable)
        .await
        .unwrap_err();
    assert!(matches!(err, SourceError::Untrusted(_)), "{err:?}");
    let err = s
        .read(&s.folder(), b"not json", &s.state("y"), Channel::Stable)
        .await
        .unwrap_err();
    assert!(matches!(err, SourceError::Untrusted(_)), "{err:?}");
    assert_eq!(read_index(&s.state("x")).await, None, "nothing kept");
}

#[tokio::test]
async fn a_copy_older_than_one_seen_is_untrusted() {
    let s = Setup::new().await;
    let state = s.state("rollback");
    s.read(&s.folder(), &s.root, &state, Channel::Stable)
        .await
        .unwrap();
    let metadata = s.repo.metadata_dir();
    let old: Vec<_> = std::fs::read_dir(&metadata)
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| (p.clone(), std::fs::read(&p).unwrap()))
        .collect();
    ops::yank(&s.repo, &s.keys, "plugins/wiki/1.0.0")
        .await
        .unwrap();
    s.read(&s.folder(), &s.root, &state, Channel::Stable)
        .await
        .unwrap();
    for (path, bytes) in &old {
        std::fs::write(path, bytes).unwrap();
    }
    let err = s
        .read(&s.folder(), &s.root, &state, Channel::Stable)
        .await
        .unwrap_err();
    assert!(matches!(err, SourceError::Untrusted(_)), "{err:?}");
}

/// Changes every metadata file whose name contains `role` after signing, its signature left
/// alone: one byte longer when `grow`, else the same length with a byte of its signature
/// flipped. Either way its hash is no longer the one the role above it signed.
fn change_after_signing(metadata: &Path, role: &str, grow: bool) {
    for entry in std::fs::read_dir(metadata).unwrap() {
        let path = entry.unwrap().path();
        if !path.file_name().unwrap().to_string_lossy().contains(role) {
            continue;
        }
        let mut bytes = std::fs::read(&path).unwrap();
        if grow {
            bytes.push(b' ');
        } else {
            let text = String::from_utf8(bytes.clone()).unwrap();
            let at = text.find("\"sig\"").unwrap() + "\"sig\": \"".len();
            let at = at + text[at..].find(|c: char| c.is_ascii_hexdigit()).unwrap();
            bytes[at] = if bytes[at] == b'0' { b'1' } else { b'0' };
        }
        std::fs::write(&path, bytes).unwrap();
    }
}

#[tokio::test]
async fn metadata_changed_after_signing_is_untrusted_not_unreachable() {
    for (role, grow) in [
        ("snapshot", true),
        ("snapshot", false),
        ("targets", true),
        ("targets", false),
    ] {
        let s = Setup::new().await;
        let state = s.state(role);
        s.read(&s.folder(), &s.root, &state, Channel::Stable)
            .await
            .unwrap();
        let address = Address::url(&serve(s.repo.dir().to_path_buf()).await).unwrap();
        let http = s.state(&format!("{role}-http"));
        s.read(&address, &s.root, &http, Channel::Stable)
            .await
            .unwrap();
        change_after_signing(&s.repo.metadata_dir(), role, grow);
        // Checked again after a success: the copies verified before are never reused.
        for (address, state) in [(s.folder(), &state), (address, &http)] {
            let err = s
                .read(&address, &s.root, state, Channel::Stable)
                .await
                .unwrap_err();
            assert!(
                matches!(err, SourceError::Untrusted(_)),
                "{role} {grow}: {err:?}"
            );
        }
    }
}

#[tokio::test]
async fn an_address_not_there_is_unreachable() {
    let s = Setup::new().await;
    // A port that was free a moment ago: nothing listens on it.
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let address = Address::url(&format!("http://127.0.0.1:{port}/repo")).unwrap();
    let err = s
        .read(&address, &s.root, &s.state("a"), Channel::Stable)
        .await
        .unwrap_err();
    assert!(matches!(err, SourceError::Unreachable(_)), "{err:?}");

    let gone = Address::Folder(s.tmp.path().join("no-such-folder"));
    let err = s
        .read(&gone, &s.root, &s.state("b"), Channel::Stable)
        .await
        .unwrap_err();
    assert!(matches!(err, SourceError::Unreachable(_)), "{err:?}");

    // A server that answers 404 for everything: no repository there.
    let empty = s.tmp.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let address = Address::url(&serve(empty).await).unwrap();
    let err = s
        .read(&address, &s.root, &s.state("c"), Channel::Stable)
        .await
        .unwrap_err();
    assert!(matches!(err, SourceError::Unreachable(_)), "{err:?}");
}

#[tokio::test]
async fn plain_http_is_refused_by_the_real_transport() {
    let s = Setup::new().await;
    let address = Address::url(&serve(s.repo.dir().to_path_buf()).await).unwrap();
    let https = HttpsTransport::new("Papote/test").unwrap();
    let err = SourceClient::new(https)
        .refresh(SourceRequest {
            address: &address,
            root: &s.root,
            state_dir: &s.state("http"),
            channel: Channel::Stable,
        })
        .await
        .unwrap_err();
    assert!(matches!(err, SourceError::Unreachable(_)), "{err:?}");
}
