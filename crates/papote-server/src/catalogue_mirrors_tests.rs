//! Tests of [`super`]: the order, the fallthrough over real TUF repositories read from folders
//! (one missing, one signed by another key, one good), and the addresses of a source.

use super::*;
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::Ed25519KeyPair;
use papote_artifacts::client::transport::HttpsTransport;
use papote_artifacts::client::{SourceClient, SourceRequest};
use papote_artifacts::ops::{self, InitKeys};
use papote_artifacts::ops_plugin::{PluginChecks, add_plugin};
use papote_artifacts::record::Channel;
use papote_artifacts::repo::{Keys, Repo};
use papote_core::plugin::sources::{SourceChannel, SourcesFile};
use std::io::Write;
use std::path::Path;

/// The package of `notes` 1.0.0 at `package`.
fn write_package(package: &Path) {
    let manifest = r#"{ "id": "notes", "name": "Notes", "version": "1.0.0", "api": 1 }"#;
    let mut w = zip::ZipWriter::new(std::fs::File::create(package).unwrap());
    w.start_file("plugin.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    w.write_all(manifest.as_bytes()).unwrap();
    w.finish().unwrap();
}

/// A repository at `<dir>/repo` holding plugin `notes` 1.0.0 on stable, signed by a key of its
/// own; its folder and root.
async fn repository(dir: &Path) -> (PathBuf, Vec<u8>) {
    tokio::fs::create_dir_all(dir).await.unwrap();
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
    let package = dir.join("notes.zip");
    let written = package.clone();
    tokio::task::spawn_blocking(move || write_package(&written))
        .await
        .unwrap();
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
    let root = tokio::fs::read(repo.root_path()).await.unwrap();
    (repo.dir().to_path_buf(), root)
}

fn catalogue_id() -> SourceId {
    SourceId::catalogue()
}

#[tokio::test]
async fn a_missing_or_unverifiable_repository_falls_through_to_the_next() {
    let tmp = tempfile::tempdir().unwrap();
    let (good, root) = repository(&tmp.path().join("good")).await;
    let (forged, _) = repository(&tmp.path().join("forged")).await;
    let missing = Address::Folder(tmp.path().join("nowhere"));
    let addresses = [
        missing,
        Address::Folder(forged),
        Address::Folder(good.clone()),
    ];
    let client = SourceClient::new(HttpsTransport::new("Papote/test").unwrap());
    let state_dir = tmp.path().join("state");
    let (root, state_dir) = (&root, &state_dir);
    let asked = Mutex::new(Vec::new());
    let (index, used) = first_verified(&catalogue_id(), &addresses, |address| {
        asked.lock().unwrap().push(address.clone());
        let client = &client;
        async move {
            client
                .refresh(SourceRequest {
                    address: &address,
                    root,
                    state_dir,
                    channel: Channel::Stable,
                })
                .await
        }
    })
    .await
    .unwrap();
    assert_eq!(used, Address::Folder(good));
    assert!(index.plugins.contains_key("notes"));
    assert_eq!(asked.into_inner().unwrap().len(), 3);
}

#[tokio::test]
async fn the_first_answer_stops_and_when_all_fail_the_first_error_is_said() {
    let a = Address::Folder(PathBuf::from("a"));
    let b = Address::Folder(PathBuf::from("b"));
    let asked = Mutex::new(Vec::new());
    let answer = first_verified(&catalogue_id(), &[a.clone(), b.clone()], |address| {
        asked.lock().unwrap().push(address.clone());
        async move { Ok::<_, SourceError>(shown(&address)) }
    })
    .await
    .unwrap();
    assert_eq!(answer, ("a".to_string(), a.clone()));
    assert_eq!(
        asked.into_inner().unwrap(),
        vec![a.clone()],
        "b is not asked"
    );

    let failed = first_verified(&catalogue_id(), &[a, b], |address| async move {
        Err::<(), _>(match shown(&address).as_str() {
            "a" => SourceError::Unreachable("a is down".into()),
            _ => SourceError::Untrusted("b is forged".into()),
        })
    })
    .await
    .unwrap_err();
    assert_eq!(failed, SourceError::Unreachable("a is down".into()));

    let none = first_verified(&catalogue_id(), &[], |_| async { Ok(()) }).await;
    assert_eq!(
        none.unwrap_err(),
        SourceError::Unreachable(NO_ADDRESS.into())
    );
}

#[test]
fn the_catalogue_is_read_from_every_address_in_order_another_source_from_its_own() {
    let catalogue = CatalogueConfig {
        addresses: vec!["https://a.test/r".into(), "https://b.test/r".into()],
        root: None,
    };
    let file = SourcesFile::default();
    let papote = file.get("papote").unwrap();
    let urls: Vec<String> = addresses_of(&catalogue, papote)
        .unwrap()
        .iter()
        .map(shown)
        .collect();
    assert_eq!(urls, vec!["https://a.test/r/", "https://b.test/r/"]);

    let export = SavedSource {
        id: SourceId::parse("copy").unwrap(),
        kind: SourceKind::OfflineExport,
        name: "Copy".into(),
        address: Some("C:/copy".into()),
        root_fingerprint: None,
        channel: SourceChannel::Stable,
        enabled: true,
        badge: None,
        last_checked: None,
        unreachable_since: None,
        problem: None,
    };
    assert_eq!(
        addresses_of(&catalogue, &export).unwrap(),
        vec![Address::Folder(PathBuf::from("C:/copy"))]
    );
}

#[test]
fn the_answered_address_is_remembered_per_source() {
    let answered = Answered::default();
    let id = catalogue_id();
    let a = Address::Folder(PathBuf::from("a"));
    let b = Address::Folder(PathBuf::from("b"));
    let both = [a.clone(), b.clone()];
    assert_eq!(answered.get_among(&id, &both), None);
    answered.set(&id, b.clone());
    assert_eq!(answered.get_among(&id, &both), Some(b));
    // The source now at another address: the old host is not asked again.
    assert_eq!(answered.get_among(&id, &[a]), None);
}
