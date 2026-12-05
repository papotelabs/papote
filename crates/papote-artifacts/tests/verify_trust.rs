//! `verify-image` against a hostile host: a copy replayed from before a yank (a rollback the
//! reader's state refuses) and a timestamp past its expiry. Keys are throwaway Ed25519 keys made
//! here, outside the repository.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

// Shared with the other test files; this one uses only the key helpers.
#[allow(dead_code)]
mod common;

use common::{make_key, one_key_for_all};
use jiff::{SignedDuration, Timestamp};
use papote_artifacts::image::{DEFAULT_REFERENCE, Digest, parse_platform_arg};
use papote_artifacts::ops;
use papote_artifacts::ops_image::{NewImage, add_image, verify_image};
use papote_artifacts::record::{ApiRange, Channel};
use papote_artifacts::repo::{Keys, Repo};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use tough::editor::RepositoryEditor;
use tough::key_source::{KeySource, LocalKeySource};

const INDEX: &str = "sha256:1111111111111111111111111111111111111111111111111111111111111111";

/// A repository holding server image 1.0.0 on beta, its one key, and the root it was made with.
struct Setup {
    tmp: TempDir,
    repo: Repo,
    key: PathBuf,
    keys: Keys,
    trusted: Vec<u8>,
}

impl Setup {
    async fn new() -> Setup {
        let tmp = tempfile::tempdir().unwrap();
        let key = make_key(tmp.path(), "all");
        let repo = Repo::at(&tmp.path().join("repo")).unwrap();
        ops::init(&repo, &one_key_for_all(&key)).await.unwrap();
        let keys = Keys::read(&repo, std::slice::from_ref(&key)).await.unwrap();
        add_image(&repo, &keys, image("1.0.0")).await.unwrap();
        let trusted = std::fs::read(repo.root_path()).unwrap();
        Setup {
            tmp,
            repo,
            key,
            keys,
            trusted,
        }
    }

    /// A state folder of its own, by name.
    fn state(&self, name: &str) -> PathBuf {
        self.tmp.path().join(name)
    }
}

fn image(version: &str) -> NewImage {
    NewImage {
        reference: DEFAULT_REFERENCE.into(),
        digest: Digest::parse(INDEX).unwrap(),
        platforms: vec![parse_platform_arg("linux/amd64").unwrap()],
        version: version.into(),
        channel: Channel::Beta,
        api: ApiRange::exactly(1),
    }
}

/// Every file of `dir`, by name, with its content.
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .map(|p| {
            let bytes = std::fs::read(&p).unwrap();
            (p, bytes)
        })
        .collect()
}

#[tokio::test]
async fn a_copy_replayed_from_before_a_yank_is_refused_once_a_newer_one_was_seen() {
    let s = Setup::new().await;
    let state = s.state("state");
    let before = verify_image(&s.repo, &s.trusted, &state, "1.0.0")
        .await
        .unwrap();
    assert!(!before.record.yanked);
    let old = files(&s.repo.metadata_dir());

    ops::yank(&s.repo, &s.keys, "papote-server/1.0.0")
        .await
        .unwrap();
    let after = verify_image(&s.repo, &s.trusted, &state, "1.0.0")
        .await
        .unwrap();
    assert!(after.record.yanked);

    // The host serves the old metadata again: still signed, still within its expiry.
    for (path, bytes) in &old {
        std::fs::write(path, bytes).unwrap();
    }
    let err = verify_image(&s.repo, &s.trusted, &state, "1.0.0")
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("Loading the repository failed"),
        "{err}"
    );

    // What the state stops: a reader with no memory takes the replay, unyanked.
    let fresh = verify_image(&s.repo, &s.trusted, &s.state("fresh"), "1.0.0")
        .await
        .unwrap();
    assert!(!fresh.record.yanked);
}

/// Re-signs the repository's metadata, every version bumped, the timestamp expiring at
/// `timestamp_expires`, as a publisher who let it lapse would leave it.
async fn sign_with_timestamp_expiring(s: &Setup, timestamp_expires: Timestamp) {
    let repository = s.repo.load().await.unwrap();
    let next = |v: NonZeroU64| v.checked_add(1).unwrap();
    let targets = next(repository.targets().signed.version);
    let snapshot = next(repository.snapshot().signed.version);
    let timestamp = next(repository.timestamp().signed.version);
    let later = Timestamp::now() + SignedDuration::from_hours(24 * 30);
    let mut editor = RepositoryEditor::from_repo(s.repo.root_path(), repository)
        .await
        .unwrap();
    editor
        .targets_version(targets)
        .unwrap()
        .targets_expires(later)
        .unwrap()
        .snapshot_version(snapshot)
        .snapshot_expires(later)
        .timestamp_version(timestamp)
        .timestamp_expires(timestamp_expires);
    let keys: Vec<Box<dyn KeySource>> = vec![Box::new(LocalKeySource {
        path: s.key.clone(),
    })];
    let signed = editor.sign(&keys).await.unwrap();
    signed.write(s.repo.metadata_dir()).await.unwrap();
}

#[tokio::test]
async fn a_timestamp_past_its_expiry_is_refused() {
    let s = Setup::new().await;
    let yesterday = Timestamp::now() - SignedDuration::from_hours(24);
    sign_with_timestamp_expiring(&s, yesterday).await;

    let err = verify_image(&s.repo, &s.trusted, &s.state("state"), "1.0.0")
        .await
        .unwrap_err();
    let said = err.to_string();
    assert!(said.contains("Loading the repository failed"), "{said}");
    assert!(said.to_lowercase().contains("expired"), "{said}");

    // The publisher's own load does not enforce expiry, so `refresh` can mend it.
    ops::refresh(&s.repo, &s.keys).await.unwrap();
    verify_image(&s.repo, &s.trusted, &s.state("state"), "1.0.0")
        .await
        .unwrap();
}

#[tokio::test]
async fn a_timestamp_within_its_expiry_is_read() {
    let s = Setup::new().await;
    let tomorrow = Timestamp::now() + SignedDuration::from_hours(24);
    sign_with_timestamp_expiring(&s, tomorrow).await;
    verify_image(&s.repo, &s.trusted, &s.state("state"), "1.0.0")
        .await
        .unwrap();
}
