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
use papote_artifacts::record::{ApiRange, Channel, Record};
use papote_artifacts::repo::{Change, Keys, Repo, target_from};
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
    ops::write_feeds(&repo, Some(base), None).await.unwrap();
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

    // `feed --installer-base`: the same feed, installers on GitHub Releases by tag.
    let github = "https://github.com/papotelabs/papote/releases/download/";
    ops::write_feeds(&repo, None, Some(github)).await.unwrap();
    let b = feed(&repo, Channel::Beta).unwrap();
    assert_eq!(
        b["platforms"]["windows-x86_64"]["url"],
        "https://github.com/papotelabs/papote/releases/download/v0.3.0-beta.1/Papote_0.3.0-beta.1_x64-setup.exe"
    );
    assert!(
        ops::write_feeds(&repo, Some(base), Some("http://github.com/x/"))
            .await
            .is_err()
    );
    assert!(ops::write_feeds(&repo, None, None).await.is_err());

    ops::promote(&repo, &keys, "papote/0.3.0-beta.1", Channel::Stable)
        .await
        .unwrap();
    ops::write_feeds(&repo, Some(base), None).await.unwrap();
    assert_eq!(
        feed(&repo, Channel::Stable).unwrap()["version"],
        "0.3.0-beta.1"
    );

    ops::yank(&repo, &keys, "papote/0.3.0-beta.1")
        .await
        .unwrap();
    ops::yank(&repo, &keys, "papote/0.2.0").await.unwrap();
    ops::write_feeds(&repo, Some(base), None).await.unwrap();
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
    ops::write_feeds(&repo, Some("https://releases.example.test/repo"), None)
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

/// A repository made with one key for every role, and that key read for signing.
async fn one_key_repo(tmp: &Path) -> (Repo, Keys) {
    let key = make_key(tmp, "all");
    let repo = Repo::at(&tmp.join("repo")).unwrap();
    ops::init(&repo, &one_key_for_all(&key)).await.unwrap();
    let keys = Keys::read(&repo, &[key]).await.unwrap();
    (repo, keys)
}

/// Every file under `dir`, hidden ones included, by path relative to it.
fn files_under(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path.strip_prefix(dir).unwrap();
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

#[tokio::test]
async fn a_source_changed_after_hashing_signs_and_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (repo, keys) = one_key_repo(tmp.path()).await;
    let before = std::fs::read(repo.metadata_dir().join("targets.json")).unwrap();

    let source = tmp.path().join("demo.zip");
    std::fs::write(&source, b"the bytes hashed").unwrap();
    let name = "plugins/demo/1.0.0/demo.zip".to_owned();
    let target = target_from(&source, &Record::new(Channel::Stable))
        .await
        .unwrap();
    // A build still writing, a sync tool: the file is not the one hashed any more.
    std::fs::write(&source, b"the bytes copied later").unwrap();
    let repository = repo.load().await.unwrap();
    let mut change = Change::keeping(&repository);
    change.targets.insert(name.clone(), target);
    change.copies.push((source, name.clone()));
    let err = repo.commit(repository, change, &keys).await.unwrap_err();
    assert!(err.to_string().contains("does not match"), "{err}");

    let after = std::fs::read(repo.metadata_dir().join("targets.json")).unwrap();
    assert_eq!(before, after, "nothing was signed");
    assert!(
        !repo.targets_dir().exists() || files_under(&repo.targets_dir()).is_empty(),
        "no copy is left: {:?}",
        files_under(&repo.targets_dir())
    );
}

#[tokio::test]
async fn a_commit_replaces_each_metadata_file_rather_than_writing_into_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (repo, keys) = one_key_repo(tmp.path()).await;
    // A second name for timestamp.json: a write in place shows through it, a replacement not.
    let other_name = tmp.path().join("other-name.json");
    let timestamp = repo.metadata_dir().join("timestamp.json");
    std::fs::hard_link(&timestamp, &other_name).unwrap();
    let old = std::fs::read(&other_name).unwrap();

    let release = installer(tmp.path(), "Papote_0.2.0_x64-setup.exe");
    ops::add_release(&repo, &keys, &release, Channel::Stable, None)
        .await
        .unwrap();
    assert_eq!(std::fs::read(&other_name).unwrap(), old);
    assert_ne!(std::fs::read(&timestamp).unwrap(), old);
    assert_eq!(
        files_under(&repo.metadata_dir()),
        [
            "1.root.json",
            "snapshot.json",
            "targets.json",
            "timestamp.json"
        ]
    );
    repo.load().await.unwrap();
}

#[tokio::test]
async fn an_export_refuses_a_file_changed_after_signing() {
    let tmp = tempfile::tempdir().unwrap();
    let (repo, keys) = one_key_repo(tmp.path()).await;
    let release = installer(tmp.path(), "Papote_0.2.0_x64-setup.exe");
    ops::add_release(&repo, &keys, &release, Channel::Stable, None)
        .await
        .unwrap();
    let published = repo.target_file("papote/0.2.0/Papote_0.2.0_x64-setup.exe");
    std::fs::write(&published, b"damaged on disk").unwrap();

    let export = tmp.path().join("export");
    let err = ops::export(&repo, &export, Channel::Stable, false)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("does not match"), "{err}");
    let shipped = Repo::at(&export).unwrap().targets_dir();
    assert!(!shipped.exists() || files_under(&shipped).is_empty());
}
