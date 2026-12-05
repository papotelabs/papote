//! The publishing flow on a real repository in a temp folder: init, add a beta then a stable
//! release and a plugin, write the feeds, promote, yank, refresh, export, and check that a
//! TUF client (`tough`, expiry enforced) trusts the result. Keys are throwaway Ed25519 keys
//! made here, in the temp folder, outside the repository.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{feed, make_key, one_key_for_all};
use papote_artifacts::image::{DEFAULT_REFERENCE, Digest, parse_platform_arg};
use papote_artifacts::ops::{self, InitKeys};
use papote_artifacts::ops_image::{NewImage, add_image, verify_image};
use papote_artifacts::ops_plugin::{PluginChecks, add_plugin};
use papote_artifacts::record::{ApiRange, Channel};
use papote_artifacts::repo::{Keys, Repo};
use std::path::{Path, PathBuf};
use tough::{RepositoryLoader, TargetName};
use url::Url;

/// A built installer with a `.sig` that names it, as the Tauri build leaves them.
fn installer(dir: &Path, file: &str) -> PathBuf {
    common::installer(dir, file, &format!("{}\n", common::tauri_sig(file)))
}

#[tokio::test]
async fn publish_promote_yank_refresh_and_export() {
    let tmp = tempfile::tempdir().unwrap();
    let keys_dir = tmp.path().join("keys");
    let build_dir = tmp.path().join("build");
    std::fs::create_dir_all(&keys_dir).unwrap();
    std::fs::create_dir_all(&build_dir).unwrap();
    let init_keys = InitKeys {
        root: make_key(&keys_dir, "root"),
        targets: make_key(&keys_dir, "targets"),
        snapshot: make_key(&keys_dir, "snapshot"),
        timestamp: make_key(&keys_dir, "timestamp"),
    };
    let repo = Repo::at(&tmp.path().join("repo")).unwrap();
    ops::init(&repo, &init_keys).await.unwrap();
    assert!(
        ops::init(&repo, &init_keys).await.is_err(),
        "init never overwrites"
    );

    let keys = Keys::read(
        &repo,
        &[
            init_keys.targets.clone(),
            init_keys.snapshot.clone(),
            init_keys.timestamp.clone(),
        ],
    )
    .await
    .unwrap();

    let beta = installer(&build_dir, "Papote_0.3.0-beta.1_x64-setup.exe");
    let added = ops::add_release(
        &repo,
        &keys,
        &beta,
        Channel::Beta,
        Some("Beta notes".into()),
    )
    .await
    .unwrap();
    assert_eq!(
        added,
        vec![
            "papote/0.3.0-beta.1/Papote_0.3.0-beta.1_x64-setup.exe",
            "papote/0.3.0-beta.1/Papote_0.3.0-beta.1_x64-setup.exe.sig"
        ]
    );
    assert!(
        ops::add_release(&repo, &keys, &beta, Channel::Beta, None)
            .await
            .is_err(),
        "a published file is immutable"
    );
    let stable = installer(&build_dir, "Papote_0.2.0_x64-setup.exe");
    ops::add_release(&repo, &keys, &stable, Channel::Stable, None)
        .await
        .unwrap();
    let package = common::plugin_zip(&build_dir, "wiki", "1.2.0", Some(">=0.2.0 <0.4.0"));
    add_plugin(
        &repo,
        &keys,
        &package,
        Channel::Stable,
        &PluginChecks::default(),
        false,
    )
    .await
    .unwrap();

    let base = "https://releases.example.test/repo";
    ops::write_feeds(&repo, base).await.unwrap();
    let s = feed(&repo, Channel::Stable).unwrap();
    assert_eq!(s["version"], "0.2.0");
    assert_eq!(
        s["platforms"]["windows-x86_64"]["signature"],
        common::tauri_sig("Papote_0.2.0_x64-setup.exe")
    );
    let b = feed(&repo, Channel::Beta).unwrap();
    assert_eq!(b["version"], "0.3.0-beta.1");
    assert_eq!(b["notes"], "Beta notes");
    assert_eq!(
        b["platforms"]["windows-x86_64"]["url"],
        "https://releases.example.test/repo/targets/papote/0.3.0-beta.1/Papote_0.3.0-beta.1_x64-setup.exe"
    );

    ops::promote(&repo, &keys, "papote/0.3.0-beta.1", Channel::Stable)
        .await
        .unwrap();
    ops::write_feeds(&repo, base).await.unwrap();
    assert_eq!(
        feed(&repo, Channel::Stable).unwrap()["version"],
        "0.3.0-beta.1"
    );

    ops::yank(&repo, &keys, "papote/0.3.0-beta.1")
        .await
        .unwrap();
    ops::yank(&repo, &keys, "papote/0.2.0").await.unwrap();
    ops::write_feeds(&repo, base).await.unwrap();
    assert!(
        feed(&repo, Channel::Stable).is_none(),
        "nothing offered, no feed"
    );
    assert!(
        repo.target_file("papote/0.2.0/Papote_0.2.0_x64-setup.exe")
            .is_file(),
        "a yanked file stays"
    );
    assert!(ops::yank(&repo, &keys, "papote/9.9.9").await.is_err());

    let version = ops::refresh(&repo, &keys).await.unwrap();
    assert!(version >= 7);

    // A client that enforces expiry trusts the repository from its root alone.
    let root = std::fs::read(repo.root_path()).unwrap();
    let client = RepositoryLoader::new(
        &root,
        Url::from_directory_path(repo.metadata_dir()).unwrap(),
        Url::from_directory_path(repo.targets_dir()).unwrap(),
    )
    .load()
    .await
    .unwrap();
    let name = TargetName::new("plugins/wiki/1.2.0/wiki-1.2.0.zip").unwrap();
    let target = &client.targets().signed.targets[&name];
    assert_eq!(target.custom["papote"], ">=0.2.0 <0.4.0");
    assert_eq!(target.custom["channel"], "stable");
    let mut stream = client.read_target(&name).await.unwrap().unwrap();
    let mut bytes = Vec::new();
    use futures_util::StreamExt;
    while let Some(chunk) = stream.next().await {
        bytes.extend_from_slice(&chunk.unwrap());
    }
    assert_eq!(bytes, std::fs::read(&package).unwrap());

    let export = tmp.path().join("export");
    let copied = ops::export(&repo, &export, Channel::Stable, true)
        .await
        .unwrap();
    assert_eq!(copied, vec!["plugins/wiki/1.2.0/wiki-1.2.0.zip"]);
    let exported = Repo::at(&export).unwrap();
    assert!(exported.root_path().is_file());
    assert!(
        !exported
            .target_file("papote/0.2.0/Papote_0.2.0_x64-setup.exe")
            .exists()
    );
    assert!(
        ops::export(&repo, &export, Channel::Stable, true)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn keys_inside_the_repository_and_unsigned_installers_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = Repo::at(&tmp.path().join("repo")).unwrap();
    std::fs::create_dir_all(repo.dir()).unwrap();
    let inside = make_key(repo.dir(), "k");
    let err = Keys::read(&repo, &[inside]).await.err().unwrap();
    assert!(
        err.to_string().contains("inside the repository folder"),
        "{err}"
    );

    let not_a_key = tmp.path().join("bad.der");
    std::fs::write(&not_a_key, "nope").unwrap();
    assert!(Keys::read(&repo, &[not_a_key]).await.is_err());

    let key = make_key(tmp.path(), "all");
    ops::init(&repo, &one_key_for_all(&key)).await.unwrap();
    let keys = Keys::read(&repo, &[key]).await.unwrap();
    let file = tmp.path().join("Papote_0.1.0_x64-setup.exe");
    std::fs::write(&file, "x").unwrap();
    let err = ops::add_release(&repo, &keys, &file, Channel::Beta, None)
        .await
        .err()
        .unwrap();
    assert!(err.to_string().contains(".sig is missing"), "{err}");
    let odd = tmp.path().join("notes.txt");
    std::fs::write(&odd, "x").unwrap();
    assert!(
        ops::add_release(&repo, &keys, &odd, Channel::Beta, None)
            .await
            .is_err()
    );
}

const INDEX: &str = "sha256:1111111111111111111111111111111111111111111111111111111111111111";
const AMD64: &str = "sha256:2222222222222222222222222222222222222222222222222222222222222222";
const ARM64: &str = "sha256:3333333333333333333333333333333333333333333333333333333333333333";

fn server_image(version: &str, digest: &str, channel: Channel) -> NewImage {
    NewImage {
        reference: DEFAULT_REFERENCE.into(),
        digest: Digest::parse(digest).unwrap(),
        platforms: vec![
            parse_platform_arg(&format!("linux/arm64={ARM64}")).unwrap(),
            parse_platform_arg(&format!("linux/amd64={AMD64}")).unwrap(),
        ],
        version: version.into(),
        channel,
        api: ApiRange::exactly(papote_core::API_VERSION),
    }
}

#[tokio::test]
async fn a_server_image_is_recorded_verified_promoted_and_yanked() {
    let tmp = tempfile::tempdir().unwrap();
    let key = make_key(tmp.path(), "all");
    let repo = Repo::at(&tmp.path().join("repo")).unwrap();
    ops::init(&repo, &one_key_for_all(&key)).await.unwrap();
    let keys = Keys::read(&repo, std::slice::from_ref(&key)).await.unwrap();
    // The operator's own copy of the root, kept apart from the repository.
    let trusted = std::fs::read(repo.root_path()).unwrap();
    let state = tmp.path().join("state");

    let added = add_image(&repo, &keys, server_image("0.4.0", INDEX, Channel::Beta))
        .await
        .unwrap();
    assert_eq!(added.target, "papote-server/0.4.0/image.json");
    assert!(!added.already);
    let written: serde_json::Value =
        serde_json::from_slice(&std::fs::read(repo.target_file(&added.target)).unwrap()).unwrap();
    assert_eq!(
        written,
        serde_json::json!({
            "reference": "ghcr.io/papotelabs/papote-server",
            "digest": INDEX,
            "version": "0.4.0",
            "platforms": [
                { "platform": "linux/amd64", "digest": AMD64 },
                { "platform": "linux/arm64", "digest": ARM64 }
            ]
        })
    );

    let again = add_image(&repo, &keys, server_image("0.4.0", INDEX, Channel::Beta))
        .await
        .unwrap();
    assert!(again.already, "the same record twice is a no-op");

    let seen = verify_image(&repo, &trusted, &state, "0.4.0")
        .await
        .unwrap();
    assert_eq!(
        seen.file.pinned(),
        format!("ghcr.io/papotelabs/papote-server@{INDEX}")
    );
    assert_eq!(seen.record.channel, Channel::Beta);
    assert_eq!(
        seen.record.api,
        Some(ApiRange::exactly(papote_core::API_VERSION))
    );
    assert!(!seen.record.yanked);
    assert!(seen.record.published.is_some());

    ops::promote(&repo, &keys, "papote-server/0.4.0", Channel::Stable)
        .await
        .unwrap();
    let seen = verify_image(&repo, &trusted, &state, "0.4.0")
        .await
        .unwrap();
    assert_eq!(seen.record.channel, Channel::Stable);
    assert_eq!(
        seen.record.api,
        Some(ApiRange::exactly(papote_core::API_VERSION)),
        "promote keeps the api range"
    );

    // No feed ever offers an image as an installer.
    ops::write_feeds(&repo, "https://releases.example.test/repo")
        .await
        .unwrap();
    assert!(feed(&repo, Channel::Stable).is_none());

    ops::yank(&repo, &keys, "papote-server/0.4.0/image.json")
        .await
        .unwrap();
    assert!(
        verify_image(&repo, &trusted, &state, "0.4.0")
            .await
            .unwrap()
            .record
            .yanked
    );
    assert!(
        verify_image(&repo, &trusted, &state, "0.5.0")
            .await
            .is_err()
    );

    let export = tmp.path().join("export");
    let copied = ops::export(&repo, &export, Channel::Stable, false)
        .await
        .unwrap();
    assert!(copied.is_empty(), "a yanked image is not exported");
}
