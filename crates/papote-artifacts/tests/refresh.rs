//! The partial refreshes (`refresh --only timestamp|snapshot`) on a real repository with one
//! key per role: they sign with their roles' keys alone, leave the other metadata
//! byte-identical, refuse any other key, refuse to paper over an expired snapshot, and a TUF
//! client (`tough`, expiry enforced, rollback state kept) accepts what they write. Keys are
//! throwaway Ed25519 keys made here, outside the repository.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

// Shared with the other test files; this one uses only the key helper.
#[allow(dead_code)]
mod common;

use common::make_key;
use jiff::{SignedDuration, Timestamp};
use papote_artifacts::image::{DEFAULT_REFERENCE, Digest, parse_platform_arg};
use papote_artifacts::ops::{self, InitKeys};
use papote_artifacts::ops_image::{NewImage, add_image, verify_image};
use papote_artifacts::ops_refresh::{Level, refresh_partial};
use papote_artifacts::record::{ApiRange, Channel};
use papote_artifacts::repo::{Keys, Repo};
use std::path::PathBuf;
use tempfile::TempDir;
use tough::editor::RepositoryEditor;
use tough::key_source::{KeySource, LocalKeySource};
use tough::schema::RoleType;

const INDEX: &str = "sha256:1111111111111111111111111111111111111111111111111111111111111111";

/// A repository with one key per role, holding server image 1.0.0, and the root it trusts.
struct Setup {
    tmp: TempDir,
    repo: Repo,
    keys: InitKeys,
    trusted: Vec<u8>,
}

impl Setup {
    async fn new() -> Setup {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("keys");
        std::fs::create_dir_all(&dir).unwrap();
        let keys = InitKeys {
            root: make_key(&dir, "root"),
            targets: make_key(&dir, "targets"),
            snapshot: make_key(&dir, "snapshot"),
            timestamp: make_key(&dir, "timestamp"),
        };
        let repo = Repo::at(&tmp.path().join("repo")).unwrap();
        ops::init(&repo, &keys).await.unwrap();
        add_image(
            &repo,
            &Keys::read(&repo, &full_keys(&keys)).await.unwrap(),
            image(),
        )
        .await
        .unwrap();
        let trusted = std::fs::read(repo.root_path()).unwrap();
        Setup {
            tmp,
            repo,
            keys,
            trusted,
        }
    }

    /// The keys of the full refresh: targets, snapshot, timestamp.
    fn full(&self) -> Vec<PathBuf> {
        full_keys(&self.keys)
    }

    /// Reads the repository as a client does, with the reader state `state`, and checks the
    /// image it holds.
    async fn client_reads(&self, state: &str) {
        verify_image(
            &self.repo,
            &self.trusted,
            &self.tmp.path().join(state),
            "1.0.0",
        )
        .await
        .unwrap();
    }

    fn metadata(&self, file: &str) -> Vec<u8> {
        std::fs::read(self.repo.metadata_dir().join(file)).unwrap()
    }

    fn version(&self, file: &str) -> u64 {
        let json: serde_json::Value = serde_json::from_slice(&self.metadata(file)).unwrap();
        json["signed"]["version"].as_u64().unwrap()
    }

    /// Re-signs everything with the editor, the snapshot and timestamp expiring at the times
    /// given: a repository left alone too long.
    async fn sign_expiring(&self, snapshot: Timestamp, timestamp: Timestamp) {
        let repository = self.repo.load().await.unwrap();
        let bump = |v: std::num::NonZeroU64| v.checked_add(1).unwrap();
        let targets = bump(repository.targets().signed.version);
        let snapshot_version = bump(repository.snapshot().signed.version);
        let timestamp_version = bump(repository.timestamp().signed.version);
        let later = Timestamp::now() + SignedDuration::from_hours(24 * 30);
        let mut editor = RepositoryEditor::from_repo(self.repo.root_path(), repository)
            .await
            .unwrap();
        editor
            .targets_version(targets)
            .unwrap()
            .targets_expires(later)
            .unwrap()
            .snapshot_version(snapshot_version)
            .snapshot_expires(snapshot)
            .timestamp_version(timestamp_version)
            .timestamp_expires(timestamp);
        let keys: Vec<Box<dyn KeySource>> = self
            .full()
            .into_iter()
            .map(|path| Box::new(LocalKeySource { path }) as Box<dyn KeySource>)
            .collect();
        editor
            .sign(&keys)
            .await
            .unwrap()
            .write(self.repo.metadata_dir())
            .await
            .unwrap();
    }
}

fn full_keys(keys: &InitKeys) -> Vec<PathBuf> {
    vec![
        keys.targets.clone(),
        keys.snapshot.clone(),
        keys.timestamp.clone(),
    ]
}

fn image() -> NewImage {
    NewImage {
        reference: DEFAULT_REFERENCE.into(),
        digest: Digest::parse(INDEX).unwrap(),
        platforms: vec![parse_platform_arg("linux/amd64").unwrap()],
        version: "1.0.0".into(),
        channel: Channel::Beta,
        api: ApiRange::exactly(1),
    }
}

fn yesterday() -> Timestamp {
    Timestamp::now() - SignedDuration::from_hours(24)
}

#[tokio::test]
async fn the_timestamp_key_alone_re_signs_the_timestamp_and_a_client_accepts_it() {
    let s = Setup::new().await;
    s.client_reads("state").await;
    let snapshot = s.metadata("snapshot.json");
    let targets = s.metadata("targets.json");
    let before = s.version("timestamp.json");

    let done = refresh_partial(
        &s.repo,
        Level::Timestamp,
        std::slice::from_ref(&s.keys.timestamp),
    )
    .await
    .unwrap();

    assert_eq!(done.timestamp_version, before + 1);
    assert_eq!(s.version("timestamp.json"), before + 1);
    assert_eq!(s.metadata("snapshot.json"), snapshot, "snapshot untouched");
    assert_eq!(s.metadata("targets.json"), targets, "targets untouched");
    assert!(done.timestamp_expires > Timestamp::now() + SignedDuration::from_hours(24 * 6));
    assert!(done.lapses_first.is_none(), "{:?}", done.lapses_first);
    // The same reader, which has seen the older timestamp, takes the newer one.
    s.client_reads("state").await;
    s.client_reads("fresh-state").await;
}

#[tokio::test]
async fn a_lapsed_timestamp_is_mended_by_the_timestamp_key_alone() {
    let s = Setup::new().await;
    let later = Timestamp::now() + SignedDuration::from_hours(24 * 30);
    s.sign_expiring(later, yesterday()).await;
    let state = s.tmp.path().join("state");
    assert!(
        verify_image(&s.repo, &s.trusted, &state, "1.0.0")
            .await
            .is_err(),
        "a client refuses the lapsed timestamp"
    );

    refresh_partial(
        &s.repo,
        Level::Timestamp,
        std::slice::from_ref(&s.keys.timestamp),
    )
    .await
    .unwrap();
    s.client_reads("state").await;
}

#[tokio::test]
async fn a_key_of_another_role_is_refused_and_nothing_is_written() {
    let s = Setup::new().await;
    let timestamp = s.metadata("timestamp.json");
    for (wrong, role) in [(&s.keys.targets, "targets"), (&s.keys.root, "root")] {
        let err = refresh_partial(&s.repo, Level::Timestamp, std::slice::from_ref(wrong))
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains(&format!("is the {role} key")), "{err}");
    }
    // The right key with a wrong one beside it is refused too: the job must not carry it.
    let err = refresh_partial(
        &s.repo,
        Level::Timestamp,
        &[s.keys.timestamp.clone(), s.keys.snapshot.clone()],
    )
    .await
    .unwrap_err()
    .to_string();
    assert!(err.contains("is the snapshot key"), "{err}");
    // A snapshot refresh refuses the targets key, and needs both its keys.
    let err = refresh_partial(
        &s.repo,
        Level::Snapshot,
        std::slice::from_ref(&s.keys.targets),
    )
    .await
    .unwrap_err()
    .to_string();
    assert!(err.contains("is the targets key"), "{err}");
    let err = refresh_partial(
        &s.repo,
        Level::Snapshot,
        std::slice::from_ref(&s.keys.timestamp),
    )
    .await
    .unwrap_err()
    .to_string();
    assert!(err.contains("snapshot and timestamp keys"), "{err}");
    // A key the root does not list at all.
    let stranger = make_key(s.tmp.path(), "stranger");
    let err = refresh_partial(&s.repo, Level::Timestamp, &[stranger])
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("not a key of this repository"), "{err}");
    assert!(
        refresh_partial(&s.repo, Level::Timestamp, &[])
            .await
            .is_err()
    );
    assert_eq!(s.metadata("timestamp.json"), timestamp, "nothing written");
}

#[tokio::test]
async fn a_key_inside_the_repository_is_refused() {
    let s = Setup::new().await;
    let inside = s.repo.dir().join("timestamp.der");
    std::fs::copy(&s.keys.timestamp, &inside).unwrap();
    let err = refresh_partial(&s.repo, Level::Timestamp, &[inside])
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("inside the repository folder"), "{err}");
}

#[tokio::test]
async fn an_expired_snapshot_needs_a_snapshot_refresh() {
    let s = Setup::new().await;
    let later = Timestamp::now() + SignedDuration::from_hours(24 * 7);
    s.sign_expiring(yesterday(), later).await;
    let timestamp = s.metadata("timestamp.json");

    let err = refresh_partial(
        &s.repo,
        Level::Timestamp,
        std::slice::from_ref(&s.keys.timestamp),
    )
    .await
    .unwrap_err()
    .to_string();
    assert!(err.contains("snapshot.json expired"), "{err}");
    assert!(err.contains("refresh --only snapshot"), "{err}");
    assert_eq!(s.metadata("timestamp.json"), timestamp, "nothing written");

    let targets = s.metadata("targets.json");
    let snapshot_before = s.version("snapshot.json");
    let done = refresh_partial(
        &s.repo,
        Level::Snapshot,
        &[s.keys.snapshot.clone(), s.keys.timestamp.clone()],
    )
    .await
    .unwrap();
    assert_eq!(done.snapshot_version, snapshot_before + 1);
    assert_eq!(s.version("snapshot.json"), snapshot_before + 1);
    assert_eq!(s.metadata("targets.json"), targets, "targets untouched");
    s.client_reads("state").await;
}

#[tokio::test]
async fn a_snapshot_expiring_before_the_new_timestamp_is_reported() {
    let s = Setup::new().await;
    let soon = Timestamp::now() + SignedDuration::from_hours(24 * 2);
    s.sign_expiring(soon, soon).await;
    let done = refresh_partial(
        &s.repo,
        Level::Timestamp,
        std::slice::from_ref(&s.keys.timestamp),
    )
    .await
    .unwrap();
    let (role, _) = done.lapses_first.unwrap();
    assert_eq!(role, RoleType::Snapshot);
}

#[tokio::test]
async fn the_full_refresh_still_works_after_partial_ones() {
    let s = Setup::new().await;
    s.client_reads("state").await;
    refresh_partial(
        &s.repo,
        Level::Timestamp,
        std::slice::from_ref(&s.keys.timestamp),
    )
    .await
    .unwrap();
    refresh_partial(
        &s.repo,
        Level::Snapshot,
        &[s.keys.snapshot.clone(), s.keys.timestamp.clone()],
    )
    .await
    .unwrap();
    let targets_before = s.version("targets.json");
    let keys = Keys::read(&s.repo, &s.full()).await.unwrap();
    let version = ops::refresh(&s.repo, &keys).await.unwrap();
    assert_eq!(version, targets_before + 1);
    s.client_reads("state").await;
}
