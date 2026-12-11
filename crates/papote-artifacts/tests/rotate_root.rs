//! `rotate-root`: the next root, signed by the old root key and the new one, is followed by a
//! client trusting `1.root.json` (the source reader, as `papote-server` uses it), and every later
//! change is signed under it; a next root missing either signature is refused. Keys are
//! throwaway Ed25519 keys made here, outside the repository.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

// Shared with the other test files; this one uses the key and zip helpers.
#[allow(dead_code)]
mod common;

use common::{make_key, one_key_for_all, zip};
use papote_artifacts::client::index::SourceIndex;
use papote_artifacts::client::problem::SourceError;
use papote_artifacts::client::transport::HttpsTransport;
use papote_artifacts::client::{Address, SourceClient, SourceRequest, root_fingerprint};
use papote_artifacts::ops::{self, InitKeys};
use papote_artifacts::ops_plugin::{PluginChecks, add_plugin};
use papote_artifacts::ops_refresh::{Level, refresh_partial};
use papote_artifacts::ops_rotate::rotate_root;
use papote_artifacts::record::Channel;
use papote_artifacts::repo::{Keys, Repo};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// A repository made with one key for every role, holding `wiki` 1.0.0, and its first root.
struct Setup {
    tmp: TempDir,
    repo: Repo,
    old: PathBuf,
    trusted: Vec<u8>,
}

impl Setup {
    async fn new() -> Setup {
        let tmp = tempfile::tempdir().unwrap();
        let old = make_key(tmp.path(), "old");
        let repo = Repo::at(&tmp.path().join("repo")).unwrap();
        ops::init(&repo, &one_key_for_all(&old)).await.unwrap();
        let s = Setup {
            trusted: std::fs::read(repo.root_path()).unwrap(),
            tmp,
            repo,
            old,
        };
        s.publish(std::slice::from_ref(&s.old), "1.0.0")
            .await
            .unwrap();
        s
    }

    /// A new key for each role.
    fn new_keys(&self) -> InitKeys {
        let dir = self.tmp.path();
        InitKeys {
            root: make_key(dir, "new-root"),
            targets: make_key(dir, "new-targets"),
            snapshot: make_key(dir, "new-snapshot"),
            timestamp: make_key(dir, "new-timestamp"),
        }
    }

    /// Publishes `wiki` `version` on stable, signed with the keys at `keys`.
    async fn publish(&self, keys: &[PathBuf], version: &str) -> Result<(), String> {
        let keys = Keys::read(&self.repo, keys)
            .await
            .map_err(|e| e.to_string())?;
        let manifest =
            serde_json::json!({ "id": "wiki", "name": "Wiki", "version": version, "api": 1 });
        let dir = self.tmp.path().join(format!("zip-{version}"));
        std::fs::create_dir_all(&dir).unwrap();
        let text = manifest.to_string();
        let package = zip(&dir, "wiki.zip", &[("plugin.json", text.as_bytes())]);
        add_plugin(
            &self.repo,
            &keys,
            &package,
            Channel::Stable,
            &PluginChecks::default(),
            false,
        )
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
    }

    /// Reads the repository as a folder source trusting the first root, with the state `name`.
    async fn read(&self, name: &str) -> Result<SourceIndex, SourceError> {
        let https = HttpsTransport::allowing_loopback_http("Papote/test").unwrap();
        let state = self.tmp.path().join("state").join(name);
        SourceClient::new(https)
            .refresh(SourceRequest {
                address: &Address::Folder(self.repo.dir().to_path_buf()),
                root: &self.trusted,
                state_dir: &state,
                channel: Channel::Stable,
            })
            .await
    }

    fn metadata(&self, file: &str) -> PathBuf {
        self.repo.metadata_dir().join(file)
    }
}

/// The versions of `wiki` an index offers.
fn versions(index: &SourceIndex) -> Vec<String> {
    index.plugins["wiki"]
        .versions
        .iter()
        .map(|v| v.version.clone())
        .collect()
}

/// Every key of `keys`, for `Keys::read`.
fn all(keys: &InitKeys) -> Vec<PathBuf> {
    vec![
        keys.targets.clone(),
        keys.snapshot.clone(),
        keys.timestamp.clone(),
    ]
}

/// Every file of `dir`, with its content.
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| {
            let bytes = std::fs::read(&p).unwrap();
            (p, bytes)
        })
        .collect();
    out.sort();
    out
}

#[tokio::test]
async fn a_rotated_root_is_followed_by_a_client_and_signs_what_comes_after() {
    let s = Setup::new().await;
    // A client that read the repository before the rotation, and one that never did.
    assert_eq!(versions(&s.read("before").await.unwrap()), ["1.0.0"]);
    let first = std::fs::read(s.repo.root_path()).unwrap();

    let new = s.new_keys();
    let rotated = rotate_root(&s.repo, &s.old, &new).await.unwrap();
    assert_eq!(rotated.root_version, 2);
    let second = std::fs::read(s.metadata("2.root.json")).unwrap();
    assert_eq!(
        std::fs::read(s.repo.root_path()).unwrap(),
        first,
        "the first root, the clients' anchor, is untouched"
    );

    for state in ["before", "fresh"] {
        let index = s.read(state).await.unwrap();
        assert_eq!(versions(&index), ["1.0.0"], "{state}");
        assert_eq!(
            index.root_fingerprint,
            root_fingerprint(&second).unwrap(),
            "{state}: the root as loaded is the new one"
        );
    }
    assert_ne!(
        root_fingerprint(&second).unwrap(),
        root_fingerprint(&first).unwrap()
    );

    // The old key signs nothing any more; the new ones sign what comes after.
    let err = s
        .publish(std::slice::from_ref(&s.old), "1.1.0")
        .await
        .unwrap_err();
    assert!(err.contains("Signing failed"), "{err}");
    s.publish(&all(&new), "1.1.0").await.unwrap();
    assert_eq!(
        versions(&s.read("before").await.unwrap()),
        ["1.1.0", "1.0.0"]
    );

    // The scheduled timestamp refresh takes the new timestamp key and refuses the old one.
    let err = refresh_partial(&s.repo, Level::Timestamp, std::slice::from_ref(&s.old))
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("not a key of this repository"),
        "{err}"
    );
    refresh_partial(
        &s.repo,
        Level::Timestamp,
        std::slice::from_ref(&new.timestamp),
    )
    .await
    .unwrap();
    s.read("before").await.unwrap();

    // Renewing with the same keys is a rotation too: version 3, chained from 1 through 2.
    let renewed = rotate_root(&s.repo, &new.root, &new).await.unwrap();
    assert_eq!(renewed.root_version, 3);
    assert!(s.metadata("3.root.json").exists());
    assert_eq!(std::fs::read(s.metadata("2.root.json")).unwrap(), second);
    for state in ["before", "after-renewal"] {
        assert_eq!(versions(&s.read(state).await.unwrap()), ["1.1.0", "1.0.0"]);
    }
}

#[tokio::test]
async fn a_next_root_signed_by_one_key_only_is_refused() {
    let s = Setup::new().await;
    s.read("before").await.unwrap();
    let new = s.new_keys();
    rotate_root(&s.repo, &s.old, &new).await.unwrap();
    let path = s.metadata("2.root.json");
    let both = std::fs::read(&path).unwrap();
    let root: serde_json::Value = serde_json::from_slice(&both).unwrap();
    let new_ids = root["signed"]["roles"]["root"]["keyids"].clone();
    let is_new = |sig: &serde_json::Value| {
        new_ids
            .as_array()
            .unwrap()
            .iter()
            .any(|id| *id == sig["keyid"])
    };
    assert_eq!(root["signatures"].as_array().unwrap().len(), 2);

    for (case, keep_new) in [("new key only", true), ("old key only", false)] {
        let mut one = root.clone();
        let kept: Vec<_> = root["signatures"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|sig| is_new(sig) == keep_new)
            .cloned()
            .collect();
        assert_eq!(kept.len(), 1, "{case}");
        one["signatures"] = serde_json::Value::Array(kept);
        std::fs::write(&path, serde_json::to_vec_pretty(&one).unwrap()).unwrap();

        for state in ["before", case] {
            let err = s.read(state).await.unwrap_err();
            assert!(
                matches!(err, SourceError::Untrusted(_)),
                "{case}, {state}: {err:?}"
            );
        }
        assert!(
            s.repo.load().await.is_err(),
            "{case}: the publisher refuses it too"
        );
    }

    // The same root with both signatures is followed: only the signatures differed.
    std::fs::write(&path, &both).unwrap();
    s.read("before").await.unwrap();
}

#[tokio::test]
async fn a_key_that_is_not_the_current_root_key_writes_nothing() {
    let s = Setup::new().await;
    let new = s.new_keys();
    let before = files(&s.repo.metadata_dir());

    // The old root key must be the current root's.
    let err = rotate_root(&s.repo, &new.root, &new).await.unwrap_err();
    assert!(err.to_string().contains("--old-root-key"), "{err}");
    assert_eq!(files(&s.repo.metadata_dir()), before);

    // After a rotation, the first root's key is no longer the current one.
    rotate_root(&s.repo, &s.old, &new).await.unwrap();
    let after = files(&s.repo.metadata_dir());
    let again = s.new_keys();
    let err = rotate_root(&s.repo, &s.old, &again).await.unwrap_err();
    assert!(err.to_string().contains("2.root.json"), "{err}");
    assert_eq!(files(&s.repo.metadata_dir()), after);
}

#[tokio::test]
async fn a_key_inside_the_repository_is_refused() {
    let s = Setup::new().await;
    let before = files(&s.repo.metadata_dir());
    let inside = make_key(s.repo.dir(), "inside");
    let mut new = s.new_keys();
    new.targets = inside.clone();

    let err = rotate_root(&s.repo, &s.old, &new).await.unwrap_err();
    assert!(err.to_string().contains("inside the repository"), "{err}");
    let err = rotate_root(&s.repo, &inside, &s.new_keys())
        .await
        .unwrap_err();
    assert!(err.to_string().contains("inside the repository"), "{err}");
    assert_eq!(files(&s.repo.metadata_dir()), before);
}
