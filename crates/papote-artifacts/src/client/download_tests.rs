// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::client::transport::HttpsTransport;
use crate::ops::{self, InitKeys};
use crate::ops_plugin::{PluginChecks, add_plugin};
use crate::record::Channel;
use crate::repo::Keys;
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::Ed25519KeyPair;
use std::io::Write as _;

fn client() -> SourceClient {
    SourceClient::new(HttpsTransport::new("Papote/test").unwrap())
}

/// The package of `notes` 1.0.0 at `zip`.
fn write_package(zip: &Path) {
    let mut w = zip::ZipWriter::new(std::fs::File::create(zip).unwrap());
    w.start_file("plugin.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    let manifest = r#"{ "id": "notes", "name": "Notes", "version": "1.0.0", "api": 1 }"#;
    w.write_all(manifest.as_bytes()).unwrap();
    w.finish().unwrap();
}

/// A folder repository at `<dir>/repo` holding `notes` 1.0.0; its root.
async fn repository(dir: &Path) -> Vec<u8> {
    let doc = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    let key = dir.join("key.der");
    tokio::fs::write(&key, doc.as_ref()).await.unwrap();
    let repo = Repo::at(&dir.join("repo")).unwrap();
    let all = InitKeys {
        root: key.clone(),
        targets: key.clone(),
        snapshot: key.clone(),
        timestamp: key.clone(),
    };
    ops::init(&repo, &all).await.unwrap();
    let keys = Keys::read(&repo, std::slice::from_ref(&key)).await.unwrap();
    let zip = dir.join("notes.zip");
    let package = zip.clone();
    tokio::task::spawn_blocking(move || write_package(&package))
        .await
        .unwrap();
    let checks = PluginChecks::default();
    add_plugin(&repo, &keys, &zip, Channel::Stable, &checks, false)
        .await
        .unwrap();
    tokio::fs::read(repo.root_path()).await.unwrap()
}

async fn open(dir: &Path, root: &[u8]) -> Opened {
    let address = Address::Folder(dir.join("repo"));
    let state = dir.join("state");
    client()
        .open(SourceRequest {
            address: &address,
            root,
            state_dir: &state,
            channel: Channel::Stable,
        })
        .await
        .unwrap()
}

#[tokio::test]
async fn a_package_is_downloaded_checked_against_its_signed_targets() {
    let tmp = tempfile::tempdir().unwrap();
    let root = repository(tmp.path()).await;
    let opened = open(tmp.path(), &root).await;
    assert!(!tmp.path().join("state").join(INDEX_FILE_NAME).exists());
    let file = &opened.plugins["notes"].versions[0].package;
    let to = tmp.path().join("got.zip");
    opened.download(file, &to, 1 << 20).await.unwrap();
    let published = tmp.path().join("repo/targets").join(&file.target);
    assert_eq!(
        std::fs::read(&to).unwrap(),
        std::fs::read(published).unwrap()
    );
}

#[tokio::test]
async fn a_tampered_package_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let root = repository(tmp.path()).await;
    let opened = open(tmp.path(), &root).await;
    let file = opened.plugins["notes"].versions[0].package.clone();
    let published = tmp.path().join("repo/targets").join(&file.target);
    let mut bytes = std::fs::read(&published).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    std::fs::write(&published, bytes).unwrap();

    let e = opened
        .download(&file, &tmp.path().join("got.zip"), 1 << 20)
        .await;
    assert!(
        matches!(e, Err(DownloadError::Source(SourceError::Untrusted(_)))),
        "{e:?}"
    );
}

#[tokio::test]
async fn a_package_over_the_cap_is_refused_unread() {
    let tmp = tempfile::tempdir().unwrap();
    let root = repository(tmp.path()).await;
    let opened = open(tmp.path(), &root).await;
    let file = &opened.plugins["notes"].versions[0].package;
    let to = tmp.path().join("got.zip");
    let e = opened.download(file, &to, 3).await;
    assert!(
        matches!(e, Err(DownloadError::TooLarge { limit: 3, .. })),
        "{e:?}"
    );
    assert!(!to.exists());
}

const INDEX_FILE_NAME: &str = crate::client::index::INDEX_FILE;
